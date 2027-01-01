//! The air surge: beeline Advanced Flight, arm a bomber wing, and take cities
//! with cavalry behind it.
//!
//! ★★★★ THE CONTROLLER NEVER REACHES THE AIR AT ALL. Every road to a late war
//! walked the melee ladder: the timed war's `choose_war_plan` (since removed)
//! built its package out of units that are `is_melee_capable()` and
//! explicitly skipped `domain == "air"`, and its unlock ranking sorted by
//! **cheapest remaining research first**, so it could only ever appoint the
//! next tech along — never a three-step beeline. The engine, meanwhile, implements the whole air layer:
//! `Action::AirStrike`, `Action::AirPillage`, `Action::AirRebase`,
//! interception, and `air_slots` on the City Center and the Aerodrome. The
//! tactical layer already flies what it is given (`UnitDoctrine::AirStrike`,
//! `ForceRole::AirStrike`, `air_strike_value`). What is missing is everything
//! upstream of the first Bomber: nothing researches toward it, nothing builds
//! the Aerodrome that trains it, and nothing schedules the attack it enables.
//!
//! The surge supplies exactly that, as one appointment with four phases:
//!
//! | phase | what it owns |
//! |---|---|
//! | `Beeline` | research is forced along `flight → radio → advanced_flight`; the Aerodrome is claimed the turn `flight` lands; cavalry bodies prebuild |
//! | `Arm` | first two Bombers and two cavalry to launch; then the wing grows to [`AIR_SURGE_BOMBERS`] and the escort to [`AIR_SURGE_BODIES`] |
//! | `Strike` | the declaration |
//! | `Exploit` | the war, pressed on the appointed city |
//!
//! **Why this shape and not another tech.** The three techs are a real chain,
//! not a guess: `flight` unlocks the Aerodrome (`data/districts.json`,
//! `air_slots: 2`), `radio` requires `flight` and is what **reveals Aluminum**
//! (`data/resources.json`), and `advanced_flight` requires `radio` and unlocks
//! the Bomber — `bombard_strength` 110 at range 10, `siege: true`, so it
//! damages walls at full rate and never stands in the ZOC that the recorded
//! melee siege spends its life negotiating. The Aluminum the Bomber costs is
//! revealed exactly one tech before the Bomber itself, which is why the
//! appointment cannot price the metal up front and instead abandons the wing
//! if none has arrived [`AIR_SURGE_ALUMINUM_GRACE`] turns after the
//! breakthrough. Mining it needs no new code: `BasicAi::builder_step` already
//! takes an unopened strategic deposit before any other tile, at any distance.
//!
//! **Why cavalry behind it.** A Bomber cannot take a city; it can only empty
//! one. The capture bodies are the light and heavy cavalry lines by
//! preference — `promotion_class` `light_cavalry` / `heavy_cavalry` — because
//! their 4–5 movement is what turns an emptied city into a captured one inside
//! the window the wing keeps it emptied, and because `cavalry: true` means
//! they ignore the zone of control that melee bodies negotiate tile by
//! tile. When the empire owns neither Horses nor Iron the surge falls back to
//! the strongest melee body it can actually build, and says so.
//!
//! **Bounded on purpose.** The surge is one appointment at a time, on one
//! objective city, and it stands down when the objective changes hands, the
//! target dies, diplomacy makes the war illegal, the launch slips past the
//! endgame reserve, or home Recovery persists. It never opens a second front — [`AdvancedAi::air_surge_open`]
//! refuses while two or more independent major wars are already on.
//! A team declaration can put multiple majors on one front.
//!
//! Off by default: registry row `air-surge`. It reaches the genome
//! unmeasured and stays off until a screen says it helps (`gene_ledger`);
//! `gene_screen --genes air-surge` prices it. ⚠ The domination lane is not a
//! free win here — `docs/eval/` records a pinned `live_target_domination`
//! losing 319 Elo while converting 22 domination victories — so this is
//! deliberately a *capability* the empire can reach, priced on its own, and
//! not a change to which victory the planner aims at.

use super::{AdvancedAi, GrandStrategy, StrategicPlan, VictoryTarget};
use crate::game::{Action, Game, Item};
use crate::name::Name;
use crate::reasoning::plain;
use crate::shared_sort::SharedSort;
use crate::think;
use crate::Pos;

/// The technology the whole appointment is built around.
/// Our military power over the surge target's at which the ground campaign
/// declares without waiting for the wing. Three is the line the opening and
/// the denial layers already treat as decisive.
pub(crate) const AIR_SURGE_GROUND_RELEASE_RATIO: f64 = 3.0;

pub(crate) const AIR_SURGE_GOAL_TECH: &str = "advanced_flight";
/// How far out the beeline may open, counted in technologies still missing on
/// the path to [`AIR_SURGE_GOAL_TECH`].
///
/// ★★★ THIS WAS THREE, AND THREE COULD NOT FIRE. The operator's "three tech
/// levels out" describes the *air chain* — `flight -> radio ->
/// advanced_flight` is exactly three — and it is the right description of an
/// empire that already holds the industrial spine beneath it. This one does
/// not. `air_surge_census_at_deployment_scale` on four 300-turn six-player
/// games recorded the closest approach the seat ever made:
///
/// | seed | closest | at turn | still missing |
/// |---|---|---|---|
/// | 941200 | 7 | 258 | flight, radio, industrialization, mass_production, square_rigging, steam_power |
/// | 941201 | 6 | 285 | flight, radio, industrialization, mass_production, steam_power |
/// | 941202 | 9 | 179 | + astronomy, scientific_theory |
/// | 941203 | 15 | 147 | + apprenticeship, banking, cartography, education, … |
///
/// Every seed is short of the same industrial branch, not of the air chain —
/// so a three-technology gate is a gate on a state the seat never reaches, and
/// the gene would have shipped provably inert. Twelve admits the measured
/// window while still refusing an ancient-era empire that would be beelining
/// twenty-five technologies; the binding gate is
/// [`AdvancedAi::air_surge_affordable`], which asks the question that actually
/// matters — whether the chain and the wing fit in the turns that remain.
pub(crate) const AIR_SURGE_TECH_HORIZON: usize = 12;
/// The sustainable wing ceiling. A Bomber consumes one Aluminum each turn, so
/// an empire making four Aluminum per turn can keep four in the air. The
/// actual target is capped by the income available after other Aluminum users;
/// see [`AdvancedAi::air_surge_bomber_goal`].
pub(crate) const AIR_SURGE_BOMBERS: usize = 4;
/// `air-wing-grows-with-the-aluminum`: the wing ceiling while the Aluminum
/// income and bank sustain more than [`AIR_SURGE_BOMBERS`]. Live Emperor
/// civvis-20261018T052256Z held 25 Aluminum (the cap) on +4 to +8 a turn from
/// turn 150 with a four-Bomber wing, and Sydney's 400 walls fell to that wing
/// in about six turns; the cap, not the metal, held the wing at four.
pub(crate) const AIR_WING_GROWN_BOMBERS: usize = 8;
/// The first two Bombers are enough to empty a defended city in a turn. The
/// other two make the campaign resilient to interception and able to clear a
/// continent, but are not a reason to leave a vulnerable neighbour at peace.
pub(crate) const AIR_SURGE_LAUNCH_BOMBERS: usize = 2;
/// Cavalry bodies that walk in and take the cities the wing empties. Four are
/// the sustained campaign package, so a captured continent can be held.
pub(crate) const AIR_SURGE_BODIES: usize = 4;
/// The cavalry capture body is preferred while it has at least this share
/// of the strongest buildable land melee body's strength.
pub(crate) const AIR_SURGE_CAVALRY_FLOOR: f64 = 0.8;
/// Two fast capture bodies are enough to begin the campaign. The remaining
/// bodies continue to build behind the opening captures.
pub(crate) const AIR_SURGE_LAUNCH_BODIES: usize = 2;
/// Standard turns that must remain after the estimated launch, or the
/// appointment is not made and a live one stands down. The timed war's melee
/// package (since removed) reserved forty; the wing needs less because it
/// does not march.
pub(crate) const AIR_SURGE_ENDGAME_RESERVE: u32 = 30;
/// Standard turns the appointment waits for Aluminum after the breakthrough
/// before it gives the wing up. `radio` reveals the deposits one tech
/// earlier, so a Builder has had that long to reach one.
pub(crate) const AIR_SURGE_ALUMINUM_GRACE: u32 = 20;
/// `bombers-fly-on-a-small-stock`: the standard turns of the launch wing's
/// unpaid upkeep a stockpile must cover, besides the wing's training cost,
/// before the goal counts the wing. The host's shortage rule is mild: every
/// unit short of its fuel loses one Strength per unpaid unit, capped at 20
/// (`UNIT_MAX_STR_REDUCTION_INSUFFICIENT_RESOURCES` in
/// `Expansion2_GlobalParameters.xml`; `Game::process_strategic_resources`),
/// so a Bomber that runs dry still bombards at 90 or better against its 110.
pub(crate) const AIR_WING_SMALL_STOCK_TURNS: u32 = 3;
/// The share of the ground ranking's wall terms a Domination wing does not
/// pay. See [`AdvancedAi::air_surge_objective_value`].
pub(crate) const AIR_SURGE_WALL_DISCOUNT: f64 = 0.75;
/// What an unconquered original capital is worth to a Domination wing on top
/// of the ground ranking's own capital credit.
pub(crate) const AIR_SURGE_CAPITAL_VALUE: f64 = 160.0;
/// A capital earns [`AIR_SURGE_CAPITAL_VALUE`] only within this many tiles of
/// one of our cities.
pub(crate) const AIR_SURGE_CAPITAL_REACH: i32 = 12;
/// What a city holding the wing's metal is worth to a surge starved of it:
/// more than any capital, because without the metal there is no wing at all.
/// See [`AdvancedAi::air_surge_metal_starved`].
pub(crate) const AIR_SURGE_METAL_CITY_VALUE: f64 = 1_000.0;
/// What a city of the rival whose victory must be denied is worth to the
/// surge. See [`AdvancedAi::air_surge_denial_rival`].
pub(crate) const AIR_SURGE_DENIAL_VALUE: f64 = 600.0;
/// Technologies from the Bomber within which the surge's own war is held
/// against a stalled-war peace offer. See
/// [`AdvancedAi::air_surge_holds_front`].
pub(crate) const AIR_SURGE_FRONT_HOLD_TECHS: usize = 2;
/// How often the appointment re-reads the home situation, in standard turns.
pub(crate) const AIR_SURGE_REVIEW_CADENCE: u32 = 5;
/// After a surge stands down, no new one is appointed for this many standard
/// turns.
///
/// ⚠ Without this the lifecycle re-appoints inside the same call that aborted:
/// `maintain_air_surge` ends by opening a surge whenever none is live, so an
/// abort whose cause is still true — no Aluminum, no base in reach — is undone
/// immediately and re-recorded every turn. The abort census would then count
/// hundreds of stand-downs for one situation, and the empire would hold its
/// research and its queues for a wing it can never build.
pub(crate) const AIR_SURGE_ABORT_COOLDOWN: u32 = 15;
/// Consecutive reviews finding a threatened home city before the appointment
/// stands down.
pub(crate) const AIR_SURGE_RECOVERY_LIMIT: u8 = 2;
/// What a claimed package item is worth against the ordinary production
/// ranking. The values sat between the timed war's (since removed) breach
/// element at 8_500 and its bodies at 8_000.
pub(crate) const AIR_SURGE_AERODROME_VALUE: f64 = 8_400.0;
pub(crate) const AIR_SURGE_BOMBER_VALUE: f64 = 8_200.0;
pub(crate) const AIR_SURGE_BODY_VALUE: f64 = 7_900.0;
/// A city this many times slower than the empire's fastest at an airfield or
/// a Bomber (plus [`AIR_SURGE_SLOW_SLACK`] turns) does not take that item:
/// the fastest city is switched to it instead. See
/// [`AdvancedAi::air_surge_fast_claim`].
pub(crate) const AIR_SURGE_SLOW_FACTOR: f64 = 1.6;
pub(crate) const AIR_SURGE_SLOW_SLACK: f64 = 3.0;
/// Each still-missing member of the package is worth this much more than the
/// last, so a city that can finish one now outbids a city that would start a
/// second copy of what is already coming.
pub(crate) const AIR_SURGE_SCARCITY_STEP: f64 = 250.0;

/// Where the appointment has got to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AirSurgePhase {
    /// Researching toward [`AIR_SURGE_GOAL_TECH`].
    Beeline,
    /// The breakthrough is in; the wing and its escort are being built.
    Arm,
    /// The package is ready and the declaration is owed.
    Strike,
    /// The war is on.
    Exploit,
}

impl AirSurgePhase {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Beeline => "beeline",
            Self::Arm => "arm",
            Self::Strike => "strike",
            Self::Exploit => "exploit",
        }
    }
}

/// The one appointed air surge.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AirSurge {
    pub(crate) target_player: usize,
    /// The current board's ephemeral city id. A fresh live mirror rebuilds
    /// these ids every frame, so it is refreshed from [`Self::objective_pos`]
    /// before the plan is evaluated.
    pub(crate) objective_city: u32,
    /// The durable identity of the objective across a fresh-board rebuild.
    /// City centres do not move, unlike the reconstruction's sequential ids.
    pub(crate) objective_pos: Pos,
    /// The capture body this surge builds and upgrades toward.
    pub(crate) body_unit: Name,
    /// Whether [`Self::body_unit`] is a light or heavy cavalry line. False
    /// means the empire could field no cavalry and the surge fell back to its
    /// strongest melee body.
    pub(crate) body_is_cavalry: bool,
    /// Whether this surge is fighting a war we did not declare, either because
    /// the appointment was made into one or the target opened it later.
    ///
    /// ★★★ THIS IS THE COUNTER-ATTACK HALF. A Bomber is as useful against a
    /// civilization attacking us as against one we chose, and the empire that
    /// most needs a wing is the one already being invaded — but an
    /// appointment made at war has no declaration to make, so every gate that
    /// reads `declared_turn` would otherwise treat it as a plan whose war
    /// somebody else opened and stand it down on the first pass.
    pub(crate) opened_at_war: bool,
    pub(crate) phase: AirSurgePhase,
    pub(crate) appointed_turn: u32,
    /// The turn [`AIR_SURGE_GOAL_TECH`] landed.
    pub(crate) tech_turn: Option<u32>,
    pub(crate) declared_turn: Option<u32>,
    pub(crate) last_reviewed_turn: u32,
    pub(crate) recovery_assessments: u8,
}

/// What the package looks like on the board right now.
/// What production and purchase scoring need. No targeting information:
/// leave the search for bases in range to the full campaign assessment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct AirSurgeProduction {
    aerodromes: usize,
    aerodromes_committed: usize,
    bombers: usize,
    bombers_committed: usize,
    bodies: usize,
    bodies_committed: usize,
    bomber_goal: usize,
}

/// What one scoring batch has asked so far; see
/// `AdvancedAi::air_surge_status_frame`.
#[derive(Clone, Copy, Default)]
pub(super) struct AirSurgeBatch {
    status: Option<AirSurgeProduction>,
    /// The city that keeps a slot for the airfield, `Some(None)` for none.
    field_slot: Option<Option<u32>>,
}

impl AirSurgeProduction {
    fn metal_ready(self) -> bool {
        self.bomber_goal >= AIR_SURGE_LAUNCH_BOMBERS
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct AirSurgeStatus {
    /// Cities holding a finished Aerodrome.
    pub(crate) aerodromes: usize,
    /// Aerodromes standing or in a queue.
    pub(crate) aerodromes_committed: usize,
    pub(crate) bombers: usize,
    pub(crate) bombers_committed: usize,
    pub(crate) bodies: usize,
    pub(crate) bodies_committed: usize,
    /// A Bomber based in one of our cities can reach the objective.
    pub(crate) wing_in_range: bool,
    /// Aluminum can support the two-Bomber launch wing, either sustainably
    /// or from a banked shortfall reserve.
    pub(crate) metal_ready: bool,
    /// The surge is a metal grab with its ground capture package ready. See
    /// `AdvancedAi::air_surge_metal_starved`.
    pub(crate) metal_grab_ready: bool,
    /// A rival's victory has to be denied, and this surge is not aimed at
    /// that rival: it must not pull the land campaign off the denial war.
    pub(crate) denial_elsewhere: bool,
}

impl AirSurgeStatus {
    /// A strike wing is built and can reach the city it was built for. The
    /// remaining Bombers are a follow-through package, not a launch delay.
    pub(crate) fn wing_ready(&self) -> bool {
        self.bombers >= AIR_SURGE_LAUNCH_BOMBERS && self.wing_in_range
    }

    /// The initial escort that takes the city the wing empties.
    pub(crate) fn escort_ready(&self) -> bool {
        self.bodies >= AIR_SURGE_LAUNCH_BODIES
    }
}

/// What one objective search shares across its comparisons. See
/// [`AdvancedAi::air_surge_objective_value`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AirSurgeObjectiveContext {
    denial: Option<usize>,
    starved_metal: Option<Name>,
}

/// Running account of what the surge did, for the journal and the screens.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AirSurgeCensus {
    pub(crate) appointments: u32,
    pub(crate) breakthroughs: u32,
    pub(crate) declarations: u32,
    pub(crate) objectives_captured: u32,
    pub(crate) aborts: std::collections::BTreeMap<&'static str, u32>,
}

/// Objective coverage for a single read-only search. Each aircraft can use
/// the same set of bases, so an objective is covered precisely when its
/// nearest base is within the launch wing's shortest required range.
pub(super) struct AirSurgeCoverage {
    bases: Vec<Pos>,
    radius: Option<i32>,
}

impl AirSurgeCoverage {
    fn launch_radius(g: &Game, pid: usize) -> Option<i32> {
        let mut longest = [i32::MIN; AIR_SURGE_LAUNCH_BOMBERS];
        let mut bombers = 0;
        for unit in g.units.values() {
            if unit.owner == pid && AdvancedAi::air_surge_is_bomber(g, unit.kind) {
                bombers += 1;
                let shortest = longest.iter_mut().min().expect("launch wing is nonempty");
                *shortest = (*shortest).max(g.rules.units[unit.kind].range);
            }
        }
        (bombers >= AIR_SURGE_LAUNCH_BOMBERS)
            .then(|| *longest.iter().min().expect("launch wing is nonempty"))
    }

    fn with_radius(g: &Game, pid: usize, radius: Option<i32>) -> Self {
        Self {
            bases: if radius.is_some() {
                AdvancedAi::air_surge_bases(g, pid)
            } else {
                Vec::new()
            },
            radius,
        }
    }

    pub(super) fn planning(g: &Game, pid: usize) -> Self {
        // Below launch strength, keep pricing the generation the empire
        // would train, even when its one existing Bomber is an older model.
        let radius = Self::launch_radius(g, pid)
            .or_else(|| AdvancedAi::air_surge_bomber(g, pid).map(|unit| g.rules.units[unit].range));
        Self::with_radius(g, pid, radius)
    }

    pub(super) fn reaches(&self, g: &Game, objective: Pos) -> bool {
        self.radius.is_some_and(|radius| {
            self.bases
                .iter()
                .any(|base| g.wdist(*base, objective) <= radius)
        })
    }
}
impl AdvancedAi {
    /// One line of the surge's running census, for simulator probes outside
    /// the crate: appointments, breakthroughs, declarations, captures and the
    /// stand-down reasons with their counts.
    pub fn air_surge_census_summary(&self) -> String {
        let census = &self.air_surge_census;
        format!(
            "appointments {} breakthroughs {} declarations {} captures {} aborts {:?}",
            census.appointments,
            census.breakthroughs,
            census.declarations,
            census.objectives_captured,
            census.aborts
        )
    }

    /// Whether an appointment is live. Read by the production reservation and
    /// by the strategy overlay; false whenever the gene is off.
    pub(crate) fn air_surge_active(&self) -> bool {
        self.air_surge_plan.is_some()
    }

    /// Whether any version of the family is on. `air-surge-2` plays INSTEAD
    /// of version one (its enable turns `air_surge` off, the way
    /// `science_victory_drive_2` replaces its v1), so every gate that used to
    /// read the v1 flag reads this instead.
    pub(crate) fn air_surge_enabled(&self) -> bool {
        self.air_surge_2
    }

    /// `air-surge-2`: the target the diplomacy pass should consult when the
    /// assessment supplies none.
    ///
    /// ★★★ THE FORMAL-WAR CLOCK NEVER RAN ON A LANE SEAT. The Arm-phase
    /// denounce below (`air_surge_opening`) exists so the five-turn Formal War
    /// countdown and the buildout run together — but `advanced_diplomacy`
    /// reaches it through `plan.target_player`, and the strategy overlay only
    /// writes that in Strike/Exploit. A seat on a victory lane assesses no
    /// rival at all, so through Beeline and Arm the opening was never called,
    /// the denounce never happened, and the declaration paid the whole clock
    /// AFTER the wing was ready. Version two hands the diplomacy pass the
    /// surge's own target whenever the assessment names nobody.
    pub(crate) fn air_surge_diplomacy_target(&self) -> Option<usize> {
        if !self.air_surge_2 {
            return None;
        }
        let surge = self.air_surge_plan.as_ref()?;
        // A counter appointed into a running war has nothing to open, so it
        // borrows no decision the assessment did not give it.
        (!surge.opened_at_war).then_some(surge.target_player)
    }

    /// `air-surge-2`: whether the surge's own front must not be offered a
    /// stalled-war peace. A Domination surge at war with its target holds
    /// that war once the wing is flying or at most
    /// [`AIR_SURGE_FRONT_HOLD_TECHS`] technologies from the Bomber.
    ///
    /// ★★★ THE SEAT MADE PEACE WITH ITS OWN BOMBER TARGET, TWICE. Live King
    /// 20260930T211803Z offered Portugal peace at turn 132 ("the war has
    /// stalled", 744 power against 278) two techs from Advanced Flight, and
    /// the Ottomans at turn 168 (1273 against 746) with two Bombers built and
    /// two more in the queue. Both offers were accepted and each stood the
    /// surge down. A war the wing is about to win is not stalled; peace only
    /// buys the target a treaty, and the next declaration pays the Formal War
    /// clock again.
    pub(crate) fn air_surge_holds_front(&self, g: &Game, pid: usize, other: usize) -> bool {
        if !self.air_surge_2 || !self.surge_plays_domination(g) || !g.is_at_war(pid, other) {
            return false;
        }
        let Some(plan) = self.air_surge_plan.as_ref() else {
            return false;
        };
        plan.target_player == other
            && (self.air_surge_status.bombers > 0
                || Self::air_surge_missing_techs(g, pid) <= AIR_SURGE_FRONT_HOLD_TECHS)
    }

    /// How many technologies still stand between the empire and the Bomber.
    /// Zero means it is already unlocked.
    pub(crate) fn air_surge_missing_techs(g: &Game, pid: usize) -> usize {
        let held = &g.players[pid].techs;
        let mut missing = usize::from(!held.contains(&Name::new(AIR_SURGE_GOAL_TECH)));
        if let Some(ancestors) = g.rules.tech_ancestors.get(AIR_SURGE_GOAL_TECH) {
            missing += ancestors
                .iter()
                .filter(|tech| !held.contains(&Name::new(tech)))
                .count();
        }
        missing
    }

    pub(super) fn air_surge_is_bomber(g: &Game, unit: Name) -> bool {
        Self::is_bomber(&g.rules.units[unit])
    }

    fn is_bomber(spec: &crate::rules::UnitSpec) -> bool {
        spec.domain.as_deref() == Some("air") && spec.promotion_class == "air_bomber"
    }

    /// A different upgrade branch can still take a city after the wing
    /// empties it. The King Gran Colombia seat held Mechanized Infantry and
    /// Tanks beside four Jet Bombers, but a Modern Armor plan counted only
    /// its one armor unit and kept its reachable Leeds sortie waiting.
    /// Within 15% of the chosen unit's strength is a useful land escort;
    /// much weaker units should not satisfy the launch requirement.
    fn air_surge_body_ready_kind(g: &Game, pid: usize, kind: Name, chosen: Name) -> bool {
        if Self::war_unit_is_at_least(g, pid, kind, chosen) {
            return true;
        }
        let (spec, floor) = (&g.rules.units[kind], &g.rules.units[chosen]);
        spec.class == "military"
            && spec.is_melee_capable()
            && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
            && spec.strength + 1e-9 >= floor.strength * 0.85
    }

    /// The strongest unlocked Bomber this empire would train, including its
    /// unique replacement and later generations. Before the research goal is
    /// known, retain its base unit for planning. A ruleset without that base
    /// switches the gene off.
    pub(crate) fn air_surge_bomber(g: &Game, pid: usize) -> Option<Name> {
        let catalog = Self::player_unit_catalog(g, pid);
        let base = catalog.iter().copied().find(|unit| {
            Self::air_surge_is_bomber(g, *unit)
                && g.rules.units[*unit].tech == Some(Name::new(AIR_SURGE_GOAL_TECH))
        })?;
        catalog
            .into_iter()
            .filter(|unit| {
                Self::air_surge_is_bomber(g, *unit)
                    && Self::war_unit_unlocked(g, pid, *unit)
                    && g.rules.units[*unit].ranged_attack_strength()
                        >= g.rules.units[base].ranged_attack_strength()
            })
            .max_by(|left, right| {
                g.rules.units[*left]
                    .ranged_attack_strength()
                    .total_cmp(&g.rules.units[*right].ranged_attack_strength())
                    .then_with(|| right.cmp(left))
            })
            .or(Some(base))
    }

    /// The district a Bomber has to be trained in.
    fn air_surge_field(g: &Game, pid: usize) -> Option<Name> {
        let bomber = Self::air_surge_bomber(g, pid)?;
        g.rules.units[bomber].requires_district
    }

    /// The capture body: the strongest cavalry the empire can build today,
    /// else the strongest land melee body it can build today. Returns the
    /// unit and whether it is cavalry, so the journal can say which happened.
    pub(crate) fn air_surge_body(g: &Game, pid: usize) -> Option<(Name, bool)> {
        let host_menu_present = !g.host_buildable.is_empty();
        let cities = host_menu_present.then(|| g.player_city_ids(pid));
        let buildable = |unit: &Name| {
            let spec = &g.rules.units[*unit];
            spec.class == "military"
                && spec.is_melee_capable()
                && !matches!(spec.domain.as_deref(), Some("sea" | "air"))
                && Self::war_unit_unlocked(g, pid, *unit)
                // The native host's positive menu is authoritative. Gran
                // Colombia offers Llaneros for Horses but no Cuirassiers
                // without Iron; selecting the stronger unbuildable unit left
                // the bomber surge with zero capture bodies.
                && cities.as_ref().is_none_or(|cities| {
                    cities.iter().any(|cid| g.can_produce(pid, *cid, &Item::Unit { unit: *unit }))
                })
        };
        let strongest = |cavalry_only: bool| {
            Self::player_unit_catalog(g, pid)
                .into_iter()
                .filter(buildable)
                .filter(|unit| {
                    !cavalry_only
                        || matches!(
                            g.rules.units[*unit].promotion_class.as_str(),
                            "light_cavalry" | "heavy_cavalry"
                        )
                })
                .max_by(|left, right| {
                    g.rules.units[*left]
                        .strength
                        .total_cmp(&g.rules.units[*right].strength)
                        .then_with(|| right.cmp(left))
                })
        };
        // ★★ A CAVALRY BODY THE CITY KILLS IS NO BODY. Live King
        // 20261001T000033Z had neither Horses nor Iron, so "the strongest
        // cavalry it can build" was a Heavy Chariot (28) at turn 190, and the
        // wing's capital siege ran forty turns without a capture: a city's
        // melee defence follows its owner's best unit. Cavalry stays the
        // preference while it is within reach of the strongest melee body;
        // a badly outclassed line hands the job to that body instead.
        let cavalry = strongest(true);
        let melee = strongest(false);
        match (cavalry, melee) {
            (Some(cav), Some(best))
                if g.rules.units[cav].strength
                    < g.rules.units[best].strength * AIR_SURGE_CAVALRY_FLOOR =>
            {
                let is_cavalry = matches!(
                    g.rules.units[best].promotion_class.as_str(),
                    "light_cavalry" | "heavy_cavalry"
                );
                Some((best, is_cavalry))
            }
            (Some(cav), _) => Some((cav, true)),
            (None, Some(best)) => Some((best, false)),
            (None, None) => None,
        }
    }

    /// Actual aircraft base tiles, including active Aerodromes, airstrips,
    /// and carriers. Their coordinates can reach beyond their city centers;
    /// share the rebase engine's ownership and pillage rules.
    pub(super) fn air_surge_bases(g: &Game, pid: usize) -> Vec<Pos> {
        let airstrip = crate::name!("airstrip");
        let aerodrome_family = g.district_family(crate::name!("aerodrome"));
        let carrier = crate::name!("aircraft_carrier");
        let mut bases: Vec<Pos> = Vec::new();
        for city in g.cities.values() {
            if city.owner == pid && g.map.get(city.pos).is_some() {
                bases.push(city.pos);
            }
        }
        for unit in g.units.values() {
            if unit.owner == pid
                && unit.kind == carrier
                && g.map.get(unit.pos).is_some()
                && g.air_capacity_at(pid, unit.pos) > 0
            {
                bases.push(unit.pos);
            }
        }
        for tile in g.map.tiles.values().as_slice() {
            if !tile.pillaged
                && (tile.improvement == Some(airstrip)
                    || tile
                        .district
                        .is_some_and(|district| g.district_family(district) == aerodrome_family))
                && g.air_capacity_at(pid, tile.pos) > 0
            {
                bases.push(tile.pos);
            }
        }
        g.map.tiles.sort_positions(&mut bases);
        bases
    }

    /// Plan with the trainable generation until a launch wing exists. Once
    /// aircraft stand, at least two must have range from one of our bases;
    /// one Jet Bomber cannot lend its range to an older partner.
    pub(super) fn air_surge_in_range(g: &Game, pid: usize, objective: Pos) -> bool {
        AirSurgeCoverage::planning(g, pid).reaches(g, objective)
    }

    /// The number of Bombers this economy can keep in the air. Four is the
    /// ceiling because a fourth plane is useful on a continent-wide campaign,
    /// while an empire's actual Aluminum income and existing consumers decide
    /// whether that ceiling is affordable.
    ///
    /// A large stockpile can bridge a shortfall for the Aluminum grace period,
    /// but only for the two-plane launch wing. It is not mistaken for a
    /// permanent four-plane income.
    pub(crate) fn air_surge_bomber_goal(g: &Game, pid: usize) -> usize {
        Self::air_surge_bomber_goal_after_spending(g, pid, 0.0, 0.0, false)
    }

    /// The bomber goal the seat plays: [`Self::air_surge_bomber_goal`], read
    /// with `bombers-fly-on-a-small-stock` when that gene is on.
    pub(crate) fn air_wing_bomber_goal(&self, g: &Game, pid: usize) -> usize {
        self.wing_on_the_bank(g, pid, self.air_wing_mined_goal(g, pid))
    }

    fn air_wing_mined_goal(&self, g: &Game, pid: usize) -> usize {
        // `air-wing-grows-with-the-aluminum`: the same reading under the
        // grown ceiling.
        if self.air_wing_grows_with_the_aluminum {
            return Self::air_surge_bomber_goal_capped(
                g,
                pid,
                0.0,
                0.0,
                self.bombers_fly_on_a_small_stock,
                AIR_WING_GROWN_BOMBERS,
            );
        }
        if self.bombers_fly_on_a_small_stock {
            Self::air_surge_bomber_goal_after_spending(g, pid, 0.0, 0.0, true)
        } else {
            Self::air_surge_bomber_goal(g, pid)
        }
    }

    pub(super) fn air_surge_supply_commitments(g: &Game, pid: usize) -> (usize, usize) {
        Self::domination_air_readiness_counts(g, pid)
    }

    pub(super) fn air_surge_bomber_goal_after_spending(
        g: &Game,
        pid: usize,
        extra_demand: f64,
        resource_cost: f64,
        small_stock: bool,
    ) -> usize {
        Self::air_surge_bomber_goal_capped(
            g,
            pid,
            extra_demand,
            resource_cost,
            small_stock,
            AIR_SURGE_BOMBERS,
        )
    }

    /// [`Self::air_surge_bomber_goal_after_spending`] under the wing ceiling
    /// `cap` ([`AIR_SURGE_BOMBERS`] there).
    pub(super) fn air_surge_bomber_goal_capped(
        g: &Game,
        pid: usize,
        extra_demand: f64,
        resource_cost: f64,
        small_stock: bool,
        cap: usize,
    ) -> usize {
        let Some(bomber) = Self::air_surge_bomber(g, pid) else {
            return 0;
        };
        let spec = &g.rules.units[bomber];
        let Some(resource) = spec.requires_resource else {
            return cap;
        };
        if spec.resource_maintenance <= f64::EPSILON {
            return cap;
        }

        let income = Self::air_surge_metal_income(g, pid, resource, extra_demand);
        let sustainable = (income.max(0.0) / spec.resource_maintenance).floor() as usize;
        let sustainable = sustainable.min(cap);
        if sustainable >= AIR_SURGE_LAUNCH_BOMBERS {
            // ★★ A BANKED STOCKPILE IS A STRIKE WINDOW. Live King
            // 20261001T030914Z mined two Aluminum a turn, banked 25 and flew a
            // two-Bomber wing one sortie at a time at Gondar. Each Bomber past
            // what the income sustains is paid for out of the bank: its
            // training cost and its upkeep for the whole Aluminum grace
            // window, so the extra wing outlasts the campaign it is built for.
            let grace = g.standard_duration(AIR_SURGE_ALUMINUM_GRACE) as f64;
            let per_extra = spec.resource_cost + spec.resource_maintenance * grace;
            let spare = g.strategic_stockpile(pid, resource) - resource_cost;
            let extra = if per_extra > f64::EPSILON && spare > 0.0 {
                (spare / per_extra).floor() as usize
            } else {
                0
            };
            return (sustainable + extra).min(cap);
        }

        // The deposit may be pillaged, traded away, or still be on a Builder's
        // route. A bank can still pay for an immediate two-Bomber strike, but
        // it must cover their training cost and the whole bounded wait for a
        // replacement source; otherwise this is not a viable wing at all.
        // `bombers-fly-on-a-small-stock`: the wait is a few turns of fuel, not
        // the grace window; past it the wing flies short at -1 Strength per
        // unpaid unit (see `AIR_WING_SMALL_STOCK_TURNS`).
        let launch_maintenance = AIR_SURGE_LAUNCH_BOMBERS as f64 * spec.resource_maintenance;
        let grace = Self::air_wing_stock_window(g, small_stock);
        let (_, committed) = Self::domination_air_readiness_counts(g, pid);
        let temporary_cost = AIR_SURGE_LAUNCH_BOMBERS.saturating_sub(committed) as f64
            * spec.resource_cost
            + (launch_maintenance - income).max(0.0) * grace;
        if g.strategic_stockpile(pid, resource) - resource_cost + f64::EPSILON >= temporary_cost {
            AIR_SURGE_LAUNCH_BOMBERS
        } else {
            sustainable
        }
    }

    /// The Bomber's metal a turn after every consumer but the Bombers:
    /// our other units of that metal, fielded and queued, and `extra_demand`.
    fn air_surge_metal_income(g: &Game, pid: usize, resource: Name, extra_demand: f64) -> f64 {
        let other_demand = g
            .units
            .values()
            .filter(|unit| unit.owner == pid && !unit.free_upkeep)
            .filter_map(|unit| {
                let unit_spec = &g.rules.units[unit.kind];
                (unit_spec.requires_resource == Some(resource)
                    && unit_spec.promotion_class != "air_bomber")
                    .then_some(unit_spec.resource_maintenance)
            })
            .chain(g.player_city_ids(pid).into_iter().flat_map(|cid| {
                g.cities[&cid].queue.iter().filter_map(|item| {
                    let (Item::Unit { unit } | Item::Formation { unit, .. }) = item else {
                        return None;
                    };
                    let queued = &g.rules.units[unit];
                    (queued.requires_resource == Some(resource)
                        && queued.promotion_class != "air_bomber")
                        .then_some(queued.resource_maintenance)
                })
            }))
            .sum::<f64>()
            + extra_demand;
        g.strategic_resource_rate(pid, resource.as_str()) - other_demand
    }

    /// `siege-buys-the-gun-resource`: the stock of the Bomber's metal that
    /// lets [`Self::air_surge_bomber_goal`] field the launch wing on the
    /// income we have: the wing's training cost past the Bombers already
    /// fielded or queued, and the launch wing's upkeep the income leaves
    /// unpaid for the Aluminum grace window, read exactly as the goal reads
    /// it. `None` without a Bomber that burns a metal.
    pub(super) fn air_surge_launch_stock(
        g: &Game,
        pid: usize,
        small_stock: bool,
    ) -> Option<(Name, f64)> {
        let bomber = Self::air_surge_bomber(g, pid)?;
        let spec = &g.rules.units[bomber];
        let resource = spec.requires_resource?;
        if spec.resource_maintenance <= f64::EPSILON {
            return None;
        }
        let income = Self::air_surge_metal_income(g, pid, resource, 0.0);
        let launch_maintenance = AIR_SURGE_LAUNCH_BOMBERS as f64 * spec.resource_maintenance;
        let grace = Self::air_wing_stock_window(g, small_stock);
        let (_, committed) = Self::domination_air_readiness_counts(g, pid);
        Some((
            resource,
            AIR_SURGE_LAUNCH_BOMBERS.saturating_sub(committed) as f64 * spec.resource_cost
                + (launch_maintenance - income).max(0.0) * grace,
        ))
    }

    /// `siege-buys-the-gun-resource`: whether the air wing wants Bombers:
    /// a live surge appointment, or Domination air readiness short of its
    /// wing.
    pub(super) fn air_wing_wants_bombers(&self, g: &Game, pid: usize) -> bool {
        self.air_surge_active() || self.domination_air_readiness_active(g, pid)
    }

    /// The turns of the launch wing's unpaid upkeep a bank must cover: the
    /// Aluminum grace window, or `AIR_WING_SMALL_STOCK_TURNS` under
    /// `bombers-fly-on-a-small-stock`.
    fn air_wing_stock_window(g: &Game, small_stock: bool) -> f64 {
        g.standard_duration(if small_stock {
            AIR_WING_SMALL_STOCK_TURNS
        } else {
            AIR_SURGE_ALUMINUM_GRACE
        }) as f64
    }

    /// Aluminum enough to train and keep the launch wing alive.
    fn air_surge_metal_ready(&self, g: &Game, pid: usize) -> bool {
        self.air_wing_bomber_goal(g, pid) >= AIR_SURGE_LAUNCH_BOMBERS
    }

    /// The Bomber's metal, once a technology has revealed it to us.
    fn air_surge_metal(g: &Game, pid: usize) -> Option<Name> {
        let bomber = Self::air_surge_bomber(g, pid)?;
        g.rules.units[bomber]
            .requires_resource
            .filter(|metal| g.resource_visible_to(pid, metal.as_str()))
    }

    /// Whether a city's territory holds a deposit of `metal` we have seen.
    fn air_surge_city_holds_metal(
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        metal: Name,
    ) -> bool {
        city.owned_tiles.iter().any(|pos| {
            g.players[pid].explored.contains(pos)
                && g.map
                    .get(*pos)
                    .is_some_and(|tile| tile.resource == Some(metal))
        })
    }

    /// `air-surge-2`, Domination lane: the wing has no Aluminum, no deposit
    /// lies in our own land to mine, and the metal is revealed.
    ///
    /// ★★★ THE METAL WAS ALL ACROSS THE BORDER. Live King 20261001T010043Z
    /// reached Advanced Flight with every one of the map's five Aluminum
    /// deposits inside a rival's borders, one three tiles from a city we had
    /// already taken, and stood the wing down "no Aluminum for the wing" at
    /// turns 170 and 194 without a Bomber ever built. A Domination seat
    /// starved of the metal takes the city that holds it: the surge aims at
    /// it and may open that war with its ground capture bodies alone.
    pub(crate) fn air_surge_metal_starved(&self, g: &Game, pid: usize) -> bool {
        if !self.air_surge_2 || !self.surge_plays_domination(g) {
            return false;
        }
        let Some(metal) = Self::air_surge_metal(g, pid) else {
            return false;
        };
        !self.air_surge_metal_ready(g, pid)
            && !g
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .any(|city| Self::air_surge_city_holds_metal(g, pid, city, metal))
            && !g
                .units
                .values()
                .any(|unit| unit.owner == pid && Self::air_surge_is_bomber(g, unit.kind))
    }

    /// Whether this plan is a metal grab: the wing is starved and its
    /// objective holds the metal.
    fn air_surge_metal_grab(&self, g: &Game, pid: usize, plan: &AirSurge) -> bool {
        self.air_surge_metal_starved(g, pid)
            && Self::air_surge_metal(g, pid).is_some_and(|metal| {
                g.city_at(plan.objective_pos)
                    .and_then(|cid| g.cities.get(&cid))
                    .is_some_and(|city| {
                        city.owner == plan.target_player
                            && Self::air_surge_city_holds_metal(g, pid, city, metal)
                    })
            })
    }

    /// A metal grab opens with the ground capture package alone.
    fn air_surge_metal_grab_ready(
        &self,
        g: &Game,
        pid: usize,
        plan: &AirSurge,
        status: &AirSurgeStatus,
    ) -> bool {
        let _ = (g, pid, plan);
        status.metal_grab_ready
    }

    /// Each city committing a Bomber removes that vacancy for the next city.
    fn air_surge_production_counts(
        &self,
        g: &Game,
        pid: usize,
        plan: &AirSurge,
    ) -> AirSurgeProduction {
        let field = Self::air_surge_field(g, pid);
        let mut status = AirSurgeProduction {
            bomber_goal: self.air_wing_bomber_goal(g, pid),
            ..AirSurgeProduction::default()
        };
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            let built = field.is_some_and(|family| g.city_has_district_family(city, family));
            let queued = field.is_some_and(|family| {
                city.queue.iter().any(|item| {
                    matches!(item, Item::District { district, .. }
                             if g.district_family(*district) == family)
                })
            });
            status.aerodromes += usize::from(built);
            status.aerodromes_committed += usize::from(built || queued);
            for item in &city.queue {
                let Some(unit) = (match item {
                    Item::Unit { unit } => Some(*unit),
                    Item::Formation { unit, .. } => Some(*unit),
                    _ => None,
                }) else {
                    continue;
                };
                if Self::air_surge_is_bomber(g, unit) {
                    status.bombers_committed += 1;
                } else if Self::air_surge_body_ready_kind(g, pid, unit, plan.body_unit) {
                    status.bodies_committed += 1;
                }
            }
        }
        for uid in g.player_unit_ids(pid) {
            let kind = g.units[&uid].kind;
            if Self::air_surge_is_bomber(g, kind) {
                status.bombers += 1;
            } else if Self::air_surge_body_ready_kind(g, pid, kind, plan.body_unit) {
                status.bodies += 1;
            }
        }
        status.bombers_committed += status.bombers;
        status.bodies_committed += status.bodies;
        status
    }

    pub(crate) fn air_surge_status(&self, g: &Game, pid: usize, plan: &AirSurge) -> AirSurgeStatus {
        let counts = self.air_surge_production_counts(g, pid, plan);
        let wing_in_range = Self::air_surge_in_range(g, pid, plan.objective_pos);
        let metal_grab = self.air_surge_metal_grab(g, pid, plan);
        let denial_elsewhere = self
            .air_surge_denial_rival(g, pid)
            .is_some_and(|rival| rival != plan.target_player);
        AirSurgeStatus {
            aerodromes: counts.aerodromes,
            aerodromes_committed: counts.aerodromes_committed,
            bombers: counts.bombers,
            bombers_committed: counts.bombers_committed,
            bodies: counts.bodies,
            bodies_committed: counts.bodies_committed,
            wing_in_range,
            metal_ready: counts.metal_ready(),
            metal_grab_ready: metal_grab && counts.bodies >= AIR_SURGE_BODIES && !denial_elsewhere,
            denial_elsewhere,
        }
    }

    /// `air-surge-2`, Domination lane: the rival whose victory the denial
    /// layer has turned the army against, read from the same actionable
    /// signal the one-war front switches on.
    ///
    /// ★★★ RELIGION WON WHILE THE WING WAS FIVE TURNS OUT. Live King
    /// 20261001T022028Z lost a Religious victory to Brazil at turn 147 with
    /// three times the military and Advanced Flight landing, its surge aimed
    /// at Egypt and Brazil; game 5 lost the same way at turn 152. When a
    /// rival's clock is the threat, the wing is aimed where the denial war is.
    pub(crate) fn air_surge_denial_rival(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.air_surge_2 || !self.surge_plays_domination(g) {
            return None;
        }
        self.actionable_victory_denial(g, pid)
            .filter(|(rival, counter)| {
                *counter == GrandStrategy::Conquest
                    && (self.domination_counter_target(g, pid, *rival)
                        || self.urgent_victory_threat(g, *rival))
            })
            .map(|(rival, _)| rival)
    }

    /// `air_surge_production_counts` through the scoring batch's frame: the batch's
    /// first answer when one is open, a fresh derivation otherwise. See
    /// `AdvancedAi::air_surge_status_frame`.
    fn air_surge_production_framed(
        &self,
        g: &Game,
        pid: usize,
        plan: &AirSurge,
    ) -> AirSurgeProduction {
        let kept = (self.air_surge_status_frame.borrow()).and_then(|batch| batch.status);
        if let Some(status) = kept {
            return status;
        }
        let status = self.air_surge_production_counts(g, pid, plan);
        if let Some(batch) = self.air_surge_status_frame.borrow_mut().as_mut() {
            batch.status = Some(status);
        }
        status
    }

    /// Non-military victory lanes that protect their own research and
    /// production races at peace instead of launching an elective bomber war.
    /// Live Series 3 Game 8 p3 (Diplomacy) and p5 (Religion) both appointed
    /// 12-tech elective surges at turn 105 while at peace and offering
    /// friendship, stalling Diplomacy/Religion research and standing-Archer
    /// Machinery upgrades for 20+ turns.
    fn air_surge_peaceful_race(&self, g: &Game) -> bool {
        matches!(
            self.active_victory_target(g),
            Some(VictoryTarget::Science | VictoryTarget::Culture)
        ) || (self.plays_planning_rules()
            && matches!(
                self.active_victory_target(g),
                Some(VictoryTarget::Religion | VictoryTarget::Diplomacy)
            ))
    }

    /// Whether the empire may open a surge at all this turn.
    ///
    /// One appointment, no second front, no surge while the homeland is
    /// already in trouble, and nothing that cannot finish before the endgame
    /// reserve.
    pub(crate) fn air_surge_open(&self, g: &Game, pid: usize) -> bool {
        if !self.air_surge_enabled()
            || self.air_surge_plan.is_some()
            // A stand-down whose cause is still true must not be undone by the
            // very call that recorded it. See `AIR_SURGE_ABORT_COOLDOWN`.
            || g.turn < self.air_surge_cooldown_until
            // Planning one breaks no treaty: the wing is some fifty turns out,
            // and the declaration still waits for a legal target.
            || (g.turn < self.peace_until && !self.surge_outlasts_a_setback(g, pid))
            || g.player_city_ids(pid).len() < 2
            || g.emergency_objective(pid).is_some()
            || Self::air_surge_bomber(g, pid).is_none()
        {
            return false;
        }
        let fronts = Self::air_surge_fronts(g, pid);
        // An explicit non-military victory race has a fixed lane to protect. At
        // peace the air package would divert research into Advanced Flight
        // and spend production on an elective war; retain the capability for
        // the defensive one-front counter below.
        if self.air_surge_peaceful_race(g) && fronts.is_empty() {
            return false;
        }
        // Under planning rules, an unchosen defensive war on a peaceful victory
        // lane must not appoint a multi-tech Advanced Flight beeline with a
        // zero-bomber wing (or hijack a Culture seat's Flight/Radio/Computers
        // road when the attacker is not an urgent victory threat).
        if self.plays_planning_rules()
            && self.air_surge_peaceful_race(g)
            && !fronts.is_empty()
            && Self::air_surge_missing_techs(g, pid) > 0
        {
            let urgent_front = fronts
                .iter()
                .any(|&enemy| self.urgent_victory_threat(g, enemy));
            if self.air_wing_bomber_goal(g, pid) == 0
                || (!urgent_front
                    && self.active_victory_target(g) == Some(VictoryTarget::Culture)
                    && !self.culture_releases_science_claims(g, pid))
            {
                return false;
            }
        }
        let reserve = g.standard_duration(AIR_SURGE_ENDGAME_RESERVE);
        if g.turn.saturating_add(reserve) >= g.max_turns {
            return false;
        }
        // The homeland is asked about last: that weighs every enemy in sight
        // against every city, and most turns the technologies already say no.
        if Self::air_surge_missing_techs(g, pid) > self.bomber_horizon(g, AIR_SURGE_TECH_HORIZON)
            || self.threatened_city(g, pid).is_some()
            || !self.air_surge_affordable(g, pid)
        {
            return false;
        }
        // At most one front. With none, the surge is the elective attack the
        // operator asked for; with exactly one, it is the counter — the wing
        // arms against the civilization already fighting us and needs no
        // declaration at all. Two fronts is a war the empire is losing, and a
        // three-technology beeline is not the answer to it.
        // A remote teammate's early war must not divert our economy to a
        // wing we cannot fund. Korea on Continents and Islands 735038
        // appointed Aachen at eleven missing techs and a goal of zero
        // Bombers. By the time its ground escort arrived, it had left
        // Domination. Wait for the launch metal or the actual technology.
        fronts.len() <= 1
            || (self.air_surge_team_front(g, pid, &fronts)
                && (Self::air_surge_missing_techs(g, pid) == 0
                    || self.air_wing_bomber_goal(g, pid) >= AIR_SURGE_LAUNCH_BOMBERS))
    }

    /// On a team board the same declaration puts every opposing seat at
    /// war. One war still gets one wing. The existing checks for threats,
    /// industry, staging and the clock apply to the whole assignment.
    fn air_surge_team_front(&self, g: &Game, pid: usize, fronts: &[usize]) -> bool {
        let [first, rest @ ..] = fronts else {
            return false;
        };
        !rest.is_empty()
            && self.air_surge_2
            && self.forced_target_player.is_none()
            && self.active_victory_target(g) == Some(VictoryTarget::Domination)
            && rest.iter().all(|&other| g.same_team(*first, other))
            && fronts
                .iter()
                .any(|&enemy| self.only_opposing_team(g, pid, enemy))
    }

    /// The majors already at war with us.
    fn air_surge_fronts(g: &Game, pid: usize) -> Vec<usize> {
        g.players
            .iter()
            .filter(|player| {
                player.id != pid && player.alive && player.is_major() && g.is_at_war(pid, player.id)
            })
            .map(|player| player.id)
            .collect()
    }

    /// Research turns to the breakthrough, and production turns for the
    /// package the empire does not yet hold, at today's science and production.
    ///
    /// Research is `war_remaining_research_cost` over `war_science_per_turn`.
    /// The wing does not march, so there is no march term.
    pub(crate) fn air_surge_launch_estimate(&self, g: &Game, pid: usize) -> (u32, u32) {
        let research = self
            .turns_to_research(
                g,
                Self::war_remaining_research_cost(g, pid, Name::new(AIR_SURGE_GOAL_TECH)),
                Self::war_science_per_turn(g, pid),
            )
            .ceil() as u32;
        // `air-surge-2` prices only the package still missing. Version one
        // re-prices the whole wing from scratch every time, which is honest
        // for the first appointment and wrong for every one after it: the
        // empire that just took a city with three Bombers alive is told a
        // second surge costs another full wing, and the endgame reserve
        // refuses the follow-up exactly when it is nearly free. This is the
        // arithmetic that lets the loop repeat.
        let (missing_field, missing_bombers, missing_bodies) = if self.air_surge_2 {
            let standing = self.air_surge_standing_package(g, pid);
            (
                usize::from(standing.0 == 0),
                AIR_SURGE_LAUNCH_BOMBERS.saturating_sub(standing.1),
                AIR_SURGE_LAUNCH_BODIES.saturating_sub(standing.2),
            )
        } else {
            (1, AIR_SURGE_LAUNCH_BOMBERS, AIR_SURGE_LAUNCH_BODIES)
        };
        let field_cost = Self::air_surge_field(g, pid)
            .map(|field| g.rules.districts[field].cost)
            .unwrap_or(0.0)
            * missing_field as f64;
        let wing_cost = Self::air_surge_bomber(g, pid)
            .map(|bomber| g.rules.units[bomber].cost)
            .unwrap_or(0.0)
            * missing_bombers as f64;
        let escort_cost = self
            .air_surge_body_preserving_wing(g, pid)
            .map(|(body, _)| g.rules.units[body].cost)
            .unwrap_or(0.0)
            * missing_bodies as f64;
        let production = ((field_cost + wing_cost + escort_cost)
            / Self::war_production_per_turn(g, pid))
        .ceil() as u32;
        (research, production)
    }

    /// The package members already standing, counted without an appointment:
    /// `(airfields, bombers, escort bodies)`. The estimate above runs before
    /// any plan exists, so unlike [`Self::air_surge_status`] this cannot read
    /// a plan's chosen body and asks [`Self::air_surge_body_preserving_wing`] what the escort
    /// would be today.
    fn air_surge_standing_package(&self, g: &Game, pid: usize) -> (usize, usize, usize) {
        let field = Self::air_surge_field(g, pid);
        let body = self.air_surge_body_preserving_wing(g, pid);
        let airfields = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| {
                field.is_some_and(|family| g.city_has_district_family(&g.cities[cid], family))
            })
            .count();
        let mut bombers = 0;
        let mut bodies = 0;
        for uid in g.player_unit_ids(pid) {
            let kind = g.units[&uid].kind;
            if Self::air_surge_is_bomber(g, kind) {
                bombers += 1;
            } else if body
                .is_some_and(|(unit, _)| Self::air_surge_body_ready_kind(g, pid, kind, unit))
            {
                bodies += 1;
            }
        }
        (airfields, bombers, bodies)
    }

    /// Whether the whole appointment — the chain and the package — fits in the
    /// turns that remain, with the endgame reserve left over.
    ///
    /// ★★★★ THIS IS THE GATE THAT MATTERS, and the census is why. The seat
    /// reaches its closest approach to Advanced Flight at turn 258 of 300 with
    /// **79 turns of research still to pay** (seed 941200); at turn 285 with
    /// 80 (941201). A gate on the technology count alone would have appointed
    /// both — a beeline that spends the last forty turns of the game
    /// researching a unit it can never build, having given up the lane the
    /// empire was actually winning. Asking whether it fits refuses exactly
    /// those and admits the games where the wing can genuinely fly.
    pub(crate) fn air_surge_affordable(&self, g: &Game, pid: usize) -> bool {
        let (research, production) = self.air_surge_launch_estimate(g, pid);
        let reserve = g.standard_duration(AIR_SURGE_ENDGAME_RESERVE);
        g.turn
            .saturating_add(research)
            .saturating_add(production)
            .saturating_add(reserve)
            < g.max_turns
    }

    /// Pick the target and the objective city: the best campaign-valued city
    /// of a legal major that a Bomber based at home can reach and a land body
    /// can walk to.
    pub(crate) fn choose_air_surge(&self, g: &Game, pid: usize) -> Option<AirSurge> {
        let (body_unit, body_is_cavalry) = self.air_surge_body_preserving_wing(g, pid)?;
        // A running war fixes the target: the counter arms against the
        // civilization already fighting us, never against a third party.
        let fronts = Self::air_surge_fronts(g, pid);
        let context = self.air_surge_objective_context(g, pid);
        let team = self.air_surge_team_front(g, pid, &fronts);
        // On one opposing team, price all the reachable objectives.
        // Choosing the first player by seat can strand a wing on a
        // different continent. A running denial still fixes the rival.
        let front = context
            .denial
            .filter(|rival| fronts.contains(rival))
            .or_else(|| fronts.first().copied().filter(|_| !team));
        let mut best: Option<(f64, usize, u32, AirSurge)> = None;
        // Read once a rival has a city to ask about.
        let coverage = std::cell::LazyCell::new(|| AirSurgeCoverage::planning(g, pid));
        for target in g.players.iter().filter(|player| {
            player.id != pid
                && player.alive
                && player.is_major()
                && front.is_none_or(|enemy| player.id == enemy)
                && (!team || fronts.contains(&player.id))
                && self.campaign_target_legal(g, pid, player.id)
        }) {
            // The wing has to be able to hit it from home. What a city is worth takes far
            // longer to tell, so none is priced that the wing does not reach.
            let mut objectives: Vec<(f64, &crate::game::City)> = g
                .cities
                .values()
                .filter(|city| {
                    city.owner == target.id
                        && (!team || g.players[pid].explored.contains(&city.pos))
                        && coverage.reaches(g, city.pos)
                })
                .map(|city| {
                    (
                        self.air_surge_objective_value_in(g, pid, city, &context),
                        city,
                    )
                })
                .collect();
            objectives.sort_by_shared(|left, right| {
                left.0.total_cmp(&right.0).then(left.1.id.cmp(&right.1.id))
            });
            for (score, city) in objectives {
                // The escort has to be able to walk to it. The wing alone is half a surge.
                if !self.army_reaches_staging(g, pid, target.id, city.pos) {
                    continue;
                }
                let opened_at_war = fronts.contains(&target.id);
                let plan = AirSurge {
                    target_player: target.id,
                    objective_city: city.id,
                    objective_pos: city.pos,
                    body_unit,
                    body_is_cavalry,
                    opened_at_war,
                    // A counter is fighting already, and production and
                    // diplomacy both read the phase later in this same turn.
                    // The lifecycle recomputes it every turn afterwards.
                    phase: if opened_at_war {
                        AirSurgePhase::Exploit
                    } else {
                        AirSurgePhase::Beeline
                    },
                    appointed_turn: g.turn,
                    tech_turn: None,
                    declared_turn: None,
                    last_reviewed_turn: g.turn,
                    recovery_assessments: 0,
                };
                if best.as_ref().is_none_or(|(old, ot, oc, _)| {
                    score < *old || (score == *old && (target.id, city.id) < (*ot, *oc))
                }) {
                    best = Some((score, target.id, city.id, plan));
                }
                // The objective list is already campaign-ranked; the first
                // reachable city is this target's attack.
                break;
            }
        }
        best.map(|(_, _, _, plan)| plan)
    }

    /// The surge's objective ranking: the ground campaign's cost, less what
    /// the wing saves on walls, less the Domination worth of an original
    /// capital. Lower is better, as for `campaign_city_value`.
    ///
    /// ★★★ THE WING WAS AIMED BY THE INFANTRY'S PRICE LIST. The ground
    /// ranking charges a walled city `55 + 0.4/HP` of breach delay and
    /// `0.16/HP` of defence, so a 400-wall capital pays ~280 in wall terms
    /// against a 180 capital credit, and the surge chose Porto, Konya, Edirne
    /// and Sivas in live King 20260930T211803Z — four border towns, no
    /// capital, a Tech loss at turn 248. A Bomber is `siege: true` and takes
    /// walls at full rate from ten tiles away, and Domination is decided only
    /// by original capitals.
    #[cfg(test)]
    pub(crate) fn air_surge_objective_value(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
    ) -> f64 {
        let context = self.air_surge_objective_context(g, pid);
        self.air_surge_objective_value_in(g, pid, city, &context)
    }

    /// What every objective comparison in one search shares, read once: the
    /// denial rival and the starved wing's metal.
    fn air_surge_objective_context(&self, g: &Game, pid: usize) -> AirSurgeObjectiveContext {
        AirSurgeObjectiveContext {
            denial: self.air_surge_denial_rival(g, pid),
            starved_metal: self
                .air_surge_metal_starved(g, pid)
                .then(|| Self::air_surge_metal(g, pid))
                .flatten(),
        }
    }

    fn air_surge_objective_value_in(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        context: &AirSurgeObjectiveContext,
    ) -> f64 {
        let ground = self.campaign_city_value(g, pid, city, GrandStrategy::Conquest);
        if !self.air_surge_2 || !self.surge_plays_domination(g) {
            return ground;
        }
        let walls = self
            .remembered_city(city.id)
            .map_or(city.wall_hp, |sighting| sighting.wall_hp)
            .max(0) as f64;
        let wall_terms = if walls > 0.0 {
            55.0 + walls * 0.56
        } else {
            0.0
        };
        // Only a capital within reach of the empire's core: once the wing is
        // ready this objective becomes the land campaign's target, and a
        // capital twenty tiles out is a march the capture bodies cannot make
        // inside the window the wing keeps it emptied (live 20261001T010043Z
        // marched on Poland's farthest city and never staged).
        let near_core = g
            .player_city_ids(pid)
            .into_iter()
            .any(|cid| g.wdist(g.cities[&cid].pos, city.pos) <= AIR_SURGE_CAPITAL_REACH);
        // `is_capital` marks the founding capital for good, whoever holds it
        // now, and every one of them must be held for the victory.
        let capital = if city.is_capital && city.owner != pid && near_core {
            AIR_SURGE_CAPITAL_VALUE
        } else {
            0.0
        };
        let metal = if context
            .starved_metal
            .is_some_and(|metal| Self::air_surge_city_holds_metal(g, pid, city, metal))
        {
            AIR_SURGE_METAL_CITY_VALUE
        } else {
            0.0
        };
        let denial = if context.denial == Some(city.owner) {
            AIR_SURGE_DENIAL_VALUE
        } else {
            0.0
        };
        ground - wall_terms * AIR_SURGE_WALL_DISCOUNT - capital - metal - denial
    }

    /// Whether the surge plays by Domination's rules: the seat's own lane, or
    /// the surge a conquest left behind when it was handed over on the live
    /// clock. That one kept its plan (#10032) but lost its research, its next
    /// target after a peace and its Aluminum, which all read the lane.
    pub(crate) fn surge_plays_domination(&self, g: &Game) -> bool {
        self.active_victory_target(g) == Some(VictoryTarget::Domination)
            || self.conquest_surge_appointed.is_some()
    }

    /// On the live clock a conquest has until turn 119 to have a wing under
    /// way, so a threatened city does not cancel its plan and the turns after a
    /// peace do not stop it from making one. In 96 Hot Seat tables against RHAI
    /// v5, 99 Domination seats: the threat cancelled 22 of 83 plans, the wait
    /// kept 31 seats without one at the hand-over, and those took 0.3 cities
    /// where a seat with a plan took 2.3.
    fn surge_outlasts_a_setback(&self, g: &Game, pid: usize) -> bool {
        self.surge_plays_domination(g) && self.conquest_keeps_the_live_clock(g, pid)
    }

    /// `air-surge-2`, Domination lane: a replacement objective for a surge
    /// that has not declared yet, with the appointment's clocks carried over.
    fn air_surge_reaim(&self, g: &Game, pid: usize, plan: &AirSurge) -> Option<AirSurge> {
        if !self.air_surge_2 || !self.surge_plays_domination(g) {
            return None;
        }
        let mut next = self.choose_air_surge(g, pid)?;
        next.appointed_turn = plan.appointed_turn;
        next.tech_turn = plan.tech_turn;
        next.last_reviewed_turn = plan.last_reviewed_turn;
        next.recovery_assessments = plan.recovery_assessments;
        Some(next)
    }

    fn record_air_surge_abort(&mut self, g: &Game, reason: &'static str) {
        *self.air_surge_census.aborts.entry(reason).or_default() += 1;
        self.air_surge_cooldown_until = g
            .turn
            .saturating_add(g.standard_duration(AIR_SURGE_ABORT_COOLDOWN));
        if self.journal().wants(crate::reasoning::Level::Strategy) {
            think!(self.journal(), Military, Strategy, "Standing down the air surge"; "{reason}");
        }
    }

    /// Pin native ownership before planning mutates its disposable board.
    /// The next host frame replaces this record with its own observation.
    pub fn observe_air_surge_city_owners(&mut self, g: &Game) {
        self.air_surge_observed_owners = Some(
            g.cities
                .values()
                .map(|city| (city.pos, city.owner))
                .collect(),
        );
    }

    /// Validate and advance the one appointed surge before any subsystem acts.
    /// This is the lifecycle authority: research, production, diplomacy and
    /// movement only read the resulting phase.
    pub(crate) fn maintain_air_surge(&mut self, g: &Game, pid: usize) {
        // Read-only on the board. The affordability estimate sweeps every
        // city's yields twice (science, then production); one scope lets the
        // second sweep and the target choice reuse the first.
        let _memo = g.query_memo();
        if !self.air_surge_enabled() {
            self.air_surge_plan = None;
            self.air_surge_status = AirSurgeStatus::default();
            return;
        }

        let fronts = Self::air_surge_fronts(g, pid);
        if let Some(mut plan) = self.air_surge_plan.take() {
            let mut target_alive = g
                .players
                .get(plan.target_player)
                .is_some_and(|target| target.alive);
            // Fresh-board live play recreates every city in the order the host
            // happened to export it this frame. That changes `City::id` even
            // while Pella, its owner, and its location are all unchanged.
            // Resolve by the City Center's stable coordinate before treating a
            // missing id as a capture; otherwise a sound bomber campaign dies
            // the turn after it was appointed.
            let objective_city = g.city_at(plan.objective_pos);
            let mut objective_owner = self.air_surge_observed_owners.as_ref().map_or_else(
                || {
                    objective_city
                        .and_then(|city| g.cities.get(&city))
                        .map(|city| city.owner)
                },
                |owners| owners.get(&plan.objective_pos).copied(),
            );
            if objective_owner == Some(plan.target_player) {
                // The owner above could only have come from this current
                // coordinate's city, so the id is safe to carry through the
                // rest of this board's tactical and diplomacy passes.
                plan.objective_city = objective_city.unwrap_or(plan.objective_city);
            }
            let mut at_war = target_alive && g.is_at_war(pid, plan.target_player);
            // The urgent rival may open the war while ordinary diplomacy is
            // still waiting on staging or its treasury. Join that front with
            // the existing investment, using the same reachable-objective
            // checks as any other counterattack handoff.
            let urgent_counter = at_war
                && plan.declared_turn.is_none()
                && !plan.opened_at_war
                && self.surge_plays_domination(g)
                && self.urgent_victory_threat(g, plan.target_player)
                && self.threatened_city(g, pid).is_none();
            // ★★ A DECLARATION IS IN FLIGHT FOR ONE HOST FRAME. Live King
            // 20260930T211803Z, turn 183: frame one declared on Edirne with four
            // Bombers in range and flew four sorties; frame two's fresh board
            // had not yet exported the war, and this lifecycle read "peace
            // closed the war", stood the wing down and paid the fifteen-turn
            // cooldown on the very turn it opened. The host showed the war on
            // turn 184. Hold the plan in Exploit for the declaring turn and the
            // next; after that the war really did not happen.
            let declaration_in_flight = self.air_surge_2
                && !at_war
                && !plan.opened_at_war
                && plan
                    .declared_turn
                    .is_some_and(|turn| g.turn.saturating_sub(turn) <= 1);
            // The investment belongs to the active front, even when a new
            // war supersedes an elective target or its city changes hands.
            // Use a known reachable replacement without an abort cooldown or
            // restarting the research and Aluminum clocks.
            //
            // ★★ NOT WHILE ITS OWN DECLARATION IS IN FLIGHT. Domination pair
            // seed 37140004: the wing opened on Gisborne at turn 162 while
            // already at war with a second rival; the next frame's board had
            // not exported the new war, so this read "not at war" and moved
            // the wing to Hastings. Gisborne was left at 76 of 200 behind
            // fallen walls and nothing was taken.
            if target_alive
                && (fronts.len() == 1 || self.air_surge_team_front(g, pid, &fronts))
                && !declaration_in_flight
                && (!at_war || objective_owner != Some(plan.target_player) || urgent_counter)
            {
                if let Some(mut counter) = self.choose_air_surge(g, pid) {
                    if (plan.declared_turn.is_some() || plan.opened_at_war)
                        && objective_owner == Some(pid)
                    {
                        self.air_surge_census.objectives_captured += 1;
                    }
                    counter.appointed_turn = plan.appointed_turn;
                    counter.tech_turn = plan.tech_turn;
                    counter.last_reviewed_turn = plan.last_reviewed_turn;
                    counter.recovery_assessments = plan.recovery_assessments;
                    think!(self.journal(), Military, Strategy,
                           "Redirecting the air surge to {}", g.cities[&counter.objective_city].name;
                           "target {} replaces {}; research and the existing wing stay committed",
                           counter.target_player, plan.target_player);
                    plan = counter;
                    objective_owner = Some(plan.target_player);
                    at_war = true;
                }
            }

            // ★★ A LOST OBJECTIVE IS NOT A LOST WING. Live King
            // 20260930T225143Z lost Cumaná at turn 114, the one base within ten
            // tiles of Groningen, and stood the whole surge down with its
            // cooldown while Rotterdam, Amsterdam and Tilburg were all still
            // under the wing's reach. Before the declaration, a Domination
            // surge whose city left its reach or its owner re-aims at the best
            // objective it can still reach, keeping its clocks and package.
            // The same goes for a war the surge was fighting that peace has
            // closed: the treaty makes that rival illegal for a while, not the
            // wing useless, so a Domination surge re-arms against the best
            // legal objective instead of paying the cooldown.
            // A declared surge whose target is still legal most likely had
            // its declaration refused; that keeps the ordinary stand-down.
            let fought = plan.declared_turn.is_some() || plan.opened_at_war;
            let peace_closed = fought
                && !at_war
                && !declaration_in_flight
                && target_alive
                && (plan.opened_at_war || !self.campaign_target_legal(g, pid, plan.target_player));
            // A starved wing whose objective holds no metal looks for one
            // that does (see `air_surge_metal_starved`).
            let metal_reaim = !fought
                && self.air_surge_metal_starved(g, pid)
                && !self.air_surge_metal_grab(g, pid, &plan);
            // The denial war's rival, when the surge is aimed elsewhere and
            // may still turn: before its declaration, or at war with that
            // rival already.
            let denial_reaim = self.air_surge_denial_rival(g, pid).is_some_and(|rival| {
                rival != plan.target_player && (!fought || g.is_at_war(pid, rival))
            });
            if (peace_closed || !fought || denial_reaim)
                && objective_owner != Some(pid)
                && (peace_closed
                    || denial_reaim
                    || metal_reaim
                    || !target_alive
                    || objective_owner != Some(plan.target_player)
                    || (!at_war && !self.campaign_target_legal(g, pid, plan.target_player))
                    || !Self::air_surge_in_range(g, pid, plan.objective_pos))
            {
                if let Some(next) = self
                    .air_surge_reaim(g, pid, &plan)
                    .filter(|next| next.objective_pos != plan.objective_pos || peace_closed)
                {
                    if let Some(city) = g.cities.get(&next.objective_city) {
                        think!(self.journal(), Military, Strategy,
                        "Re-aiming the air surge at {}", city.name;
                        "{}; research, clocks and the package stay committed",
                        if peace_closed {
                            "peace closed the war it was fighting"
                        } else {
                            "its city left the wing's reach, its owner or the legal targets"
                        });
                    }
                    // `choose_air_surge` only names a living major.
                    target_alive = true;
                    at_war = g.is_at_war(pid, next.target_player);
                    objective_owner = Some(next.target_player);
                    plan = next;
                }
            }
            let mut ended = false;
            if objective_owner != Some(plan.target_player) {
                if (plan.declared_turn.is_some() || plan.opened_at_war)
                    && objective_owner == Some(pid)
                {
                    self.air_surge_census.objectives_captured += 1;
                    think!(self.journal(), Military, Strategy,
                           "The air surge has taken its city";
                           "{} turns from appointment, {} from declaration",
                           g.turn.saturating_sub(plan.appointed_turn),
                           plan.declared_turn.map_or(0, |turn| g.turn.saturating_sub(turn)));
                } else {
                    self.record_air_surge_abort(g, "objective changed owner");
                }
                ended = true;
            } else if !target_alive {
                self.record_air_surge_abort(g, "target no longer alive");
                ended = true;
            } else if !at_war && !self.campaign_target_legal(g, pid, plan.target_player) {
                self.record_air_surge_abort(g, "diplomacy made war illegal");
                ended = true;
            } else if !at_war
                && !fought
                && self.air_surge_denial_rival(g, pid) != Some(plan.target_player)
                && self.air_surge_peaceful_race(g)
                && self.conquest_surge_appointed != Some(plan.appointed_turn)
            {
                // `air_surge_open` starts none for such a seat at peace, so one
                // left from a time it aimed elsewhere ends too. Game
                // rhai5-ffa-20261225T120025Z, seat 2: `lane-takes-the-weak-
                // neighbour` sent it at Inca at turn 130 and back to Science at
                // 135; on turn 144 its new pad still put a Bomber for Inca
                // ahead of the Moon Landing. The surge a whole game of conquest
                // left behind is another matter: `hand_over_a_stalled_conquest`
                // names it, and it may finish.
                self.record_air_surge_abort(g, "the seat is back in its own race");
                ended = true;
            } else if at_war && plan.declared_turn.is_none() && !plan.opened_at_war {
                if self.surge_plays_domination(g) {
                    // The rival's declaration removes our diplomatic wait; it
                    // does not make the already funded wing or capture body
                    // obsolete. Exploit still waits for readiness before it
                    // can redirect a ground siege to the air objective.
                    plan.opened_at_war = true;
                    think!(self.journal(), Military, Strategy,
                           "Keeping the air surge after the target opened war";
                           "the bomber wing and capture body remain appointed against the same city");
                } else {
                    self.record_air_surge_abort(g, "target opened the war first");
                    ended = true;
                }
            } else if (plan.declared_turn.is_some() || plan.opened_at_war)
                && !at_war
                && !declaration_in_flight
            {
                self.record_air_surge_abort(g, "peace closed the war");
                ended = true;
            }

            if !ended {
                let tech_owned = g.players[pid]
                    .techs
                    .contains(&Name::new(AIR_SURGE_GOAL_TECH));
                // A planning board can grant a speculative random technology
                // (for example, Nalanda's first Mahavihara). The next observed
                // board is authoritative: without the breakthrough, no resource
                // deadline has started, even if the previous projection owned it.
                if !tech_owned {
                    plan.tech_turn = None;
                }
                if tech_owned && plan.tech_turn.is_none() {
                    plan.tech_turn = Some(g.turn);
                    self.air_surge_census.breakthroughs += 1;
                }
                (plan.body_unit, plan.body_is_cavalry) =
                    self.air_resource_capture_body(g, pid, (plan.body_unit, plan.body_is_cavalry));
                let status = self.air_surge_status(g, pid, &plan);
                let reserve = g.standard_duration(AIR_SURGE_ENDGAME_RESERVE);
                let grace = g.standard_duration(AIR_SURGE_ALUMINUM_GRACE);
                let fighting = plan.declared_turn.is_some() || plan.opened_at_war;
                if !fighting && g.turn.saturating_add(reserve) >= g.max_turns {
                    self.record_air_surge_abort(g, "the surge slipped past the endgame reserve");
                    ended = true;
                } else if !fighting && !status.wing_in_range {
                    // Cities are lost and founded; a surge whose objective no
                    // longer sits under any of our airfields is not a surge.
                    self.record_air_surge_abort(g, "no base left within the wing's reach");
                    ended = true;
                } else if plan
                    .tech_turn
                    .is_some_and(|turn| g.turn.saturating_sub(turn) >= grace)
                    && status.bombers == 0
                    && !status.metal_ready
                    && !self.air_surge_metal_grab(g, pid, &plan)
                {
                    self.record_air_surge_abort(g, "no Aluminum for the wing");
                    ended = true;
                } else {
                    let cadence = g.standard_duration(AIR_SURGE_REVIEW_CADENCE).max(1);
                    if g.turn.saturating_sub(plan.last_reviewed_turn) >= cadence {
                        plan.last_reviewed_turn = g.turn;
                        if self.threatened_city(g, pid).is_some() {
                            plan.recovery_assessments = plan.recovery_assessments.saturating_add(1);
                        } else {
                            plan.recovery_assessments = 0;
                        }
                    }
                    if !fighting
                        && plan.recovery_assessments >= AIR_SURGE_RECOVERY_LIMIT
                        && !self.surge_outlasts_a_setback(g, pid)
                    {
                        self.record_air_surge_abort(
                            g,
                            "home Recovery persisted for two assessments",
                        );
                        ended = true;
                    } else if at_war || declaration_in_flight {
                        plan.phase = AirSurgePhase::Exploit;
                    } else if !tech_owned {
                        plan.phase = AirSurgePhase::Beeline;
                    } else if !((status.wing_ready() && status.escort_ready())
                        || self.air_surge_metal_grab_ready(g, pid, &plan, &status))
                        || !fronts.is_empty()
                    {
                        // If no reachable counter was available (or several
                        // wars are running), retain the package but do not let
                        // its peacetime target override the active campaign.
                        plan.phase = AirSurgePhase::Arm;
                    } else {
                        plan.phase = AirSurgePhase::Strike;
                    }
                }
                if !ended {
                    self.air_surge_status = status;
                    self.air_surge_plan = Some(plan);
                }
            }
            if ended {
                self.conquest_surge_appointed = None;
                self.air_surge_plan = None;
                self.air_surge_status = AirSurgeStatus::default();
            }
        }

        if self.air_surge_plan.is_none() && self.air_surge_open(g, pid) {
            if let Some(plan) = self.choose_air_surge(g, pid) {
                self.air_surge_census.appointments += 1;
                if let Some(city) = g.cities.get(&plan.objective_city) {
                    think!(self.journal(), Military, Strategy,
                           "Appointing an air surge against {}", city.name;
                           "beeline {} ({} techs out), raise an {} and {} {}s, take the city with {} {}{}",
                           plain(AIR_SURGE_GOAL_TECH),
                           Self::air_surge_missing_techs(g, pid),
                           Self::air_surge_field(g, pid)
                               .map(|field| plain(field.as_str()))
                               .unwrap_or_else(|| "airfield".to_string()),
                           self.air_wing_bomber_goal(g, pid),
                           Self::air_surge_bomber(g, pid)
                               .map(|unit| plain(unit.as_str()))
                               .unwrap_or_else(|| "bomber".to_string()),
                           AIR_SURGE_BODIES,
                           plain(plan.body_unit.as_str()),
                           if plan.body_is_cavalry { "" } else { " (no cavalry available)" });
                }
                self.air_surge_status = self.air_surge_status(g, pid, &plan);
                self.air_surge_plan = Some(plan);
            }
        }
    }

    /// Only a known fuel gap can defer a ground upgrade. A deposit we can
    /// connect now (or repair) remains a useful near-term source; offshore Oil
    /// without Plastics does not. Unknown fuel must still be researched.
    fn air_surge_upgrade_lacks_fuel(g: &Game, pid: usize, goal: Name) -> bool {
        let mut matched = false;
        for unit in g.units.values().filter(|unit| unit.owner == pid) {
            let held = &g.rules.units[unit.kind];
            if held.class != "military" || matches!(held.domain.as_deref(), Some("sea" | "air")) {
                continue;
            }
            let Some(next) = held.upgrade_to else {
                continue;
            };
            let next = &g.rules.units[g.player_unit_replacement(pid, next)];
            if !next.buildable
                || next.tech != Some(goal)
                || next.strength.max(next.ranged_attack_strength())
                    <= held.strength.max(held.ranged_attack_strength())
            {
                continue;
            }
            matched = true;
            let Some(resource) = next.requires_resource else {
                return false;
            };
            if !g.resource_visible_to(pid, resource.as_str())
                || g.strategic_stockpile(pid, resource) > 0.0
                || g.strategic_resource_rate(pid, resource.as_str()) > 0.0
            {
                return false;
            }
            let connects = |improvement: Name| {
                g.rules.improvements[improvement]
                    .resources
                    .contains(&resource)
            };
            let source = g
                .cities
                .values()
                .filter(|city| city.owner == pid)
                .any(|city| {
                    city.owned_tiles.iter().any(|pos| {
                        g.map.get(*pos).is_some_and(|tile| {
                            tile.resource == Some(resource)
                                && !tile.flooded
                                && (*pos == city.pos
                                    || tile.improvement.is_some_and(connects)
                                    || g.valid_improvements(pid, *pos).into_iter().any(connects))
                        })
                    })
                });
            if source {
                return false;
            }
        }
        matched
    }

    /// `air-surge-2`: a Domination seat inside the appointment horizon
    /// researches toward the Bomber whether or not an appointment is live.
    ///
    /// ★★★ THE BEELINE DIED WITH EVERY STAND-DOWN. Research followed the
    /// appointment, and the appointment is fragile: live King
    /// 20260930T221624Z appointed at turn 110 (ten techs out) against Sweden,
    /// Sweden's peace stood it down at 115, and the fifteen-turn cooldown
    /// handed research back to the lane scorer with nothing steering it to
    /// the Bomber. Who the wing will fight can change; that the Domination
    /// seat wants the wing does not. The same gates as an appointment apply:
    /// the horizon and the whole chain and package fitting before the
    /// endgame reserve.
    ///
    /// ⚠ A threatened home does not switch this off. It already hands the
    /// slot to a nearer ground upgrade through the wartime-modernization
    /// yield below; switching the beeline off as well sent live 225143Z's
    /// research to the lane scorer instead ("Researching economics | worth 17
    /// to the conquest plan" at turn 140, three techs from the Bomber, with
    /// neither the wing nor the army modernizing).
    pub(crate) fn air_surge_lane_beeline(&self, g: &Game, pid: usize) -> bool {
        self.air_surge_2
            && self.surge_plays_domination(g)
            && !g.players[pid]
                .techs
                .contains(&Name::new(AIR_SURGE_GOAL_TECH))
            && g.player_city_ids(pid).len() >= 2
            && Self::air_surge_bomber(g, pid).is_some()
            && Self::air_surge_missing_techs(g, pid) <= self.bomber_horizon(g, AIR_SURGE_TECH_HORIZON)
            && self.air_surge_affordable(g, pid)
    }

    /// Read the sole met major's public strategic catalogue before planning.
    /// Only a queried catalogue can establish that Aluminum is not available
    /// now. Run this on every bridge decision so an old offer, empty list,
    /// or rival cannot carry over to a new frame.
    pub fn observe_native_duel_aluminum_offer(&mut self, state: &crate::mirror::StateSnapshot) {
        self.native_duel_rival_aluminum_offer = (|| {
            let [rival] = state.rivals.as_slice() else {
                return None;
            };
            if state.seat.players != 2
                || rival.player == usize::try_from(state.seat.local_player).ok()?
                || rival.at_war
            {
                return None;
            }
            let offers = rival.tradeable_strategics.as_ref()?;
            match offers.get("RESOURCE_ALUMINUM").copied().unwrap_or(0) {
                0 => Some(false),
                quantity if quantity > 0 => Some(true),
                _ => None,
            }
        })();
    }

    /// In the native two-player Conquest/Score game, the other major cannot
    /// supply fuel while at war or when its current catalogue offers none.
    /// Once the host has revealed the resource and explicitly read back no
    /// bank or income, an unfinished Bomber technology must not outrank useful
    /// ground research unless there is a known non-enemy deposit within
    /// reach. A neutral deposit outside our Loyalty reach counts only if a
    /// committed Settler is close to establishing access. This does not
    /// close the wing appointment or forbid ordinary Advanced Flight research.
    ///
    /// France T9 t118: Radio was known, Aluminum bank and income were zero,
    /// all mapped plots lacked a revealed deposit, and the only rival was
    /// at war with us. The beeline vetoed the ground window and picked
    /// Advanced Flight. We never fielded a Bomber.
    ///
    /// Mongolia T9 20261203T004851Z, turn 128: the only neutral Aluminum
    /// was 17 tiles from our nearest city with no Settler in the field.
    /// The others belonged to our war opponent. The air goal still took
    /// Advanced Flight over Ballistics, the standing army's path to Steel.
    fn native_duel_air_research_has_no_fuel(&self, g: &Game, pid: usize) -> bool {
        let v = &g.victory_conditions;
        if !self.air_surge_2
            || pid != crate::game::MIRRORED_SEAT
            || g.host_observed.is_empty()
            || g.game_speed != crate::setup::GameSpeed::Online
            || !v.domination
            || !v.score
            || v.science
            || v.culture
            || v.religious
            || v.diplomatic
            || crate::mirror::modeled_major_player_count(g) != 2
            || !self.surge_plays_domination(g)
            || g.players[pid]
                .techs
                .contains(&Name::new(AIR_SURGE_GOAL_TECH))
        {
            return false;
        }
        let Some(metal) = Self::air_surge_metal(g, pid) else {
            return false;
        };
        if !g.is_at_war(pid, 1)
            && (metal != crate::name!("aluminum")
                || self.native_duel_rival_aluminum_offer != Some(false))
        {
            return false;
        }
        if g.players[pid].strategic_resources.get(&metal) != Some(&0.0)
            || !g
                .observed_strategic_income_adjustments
                .get(&pid)
                .is_some_and(|income| income.contains_key(&metal))
            || g.strategic_resource_rate(pid, metal.as_str()) > 0.0
        {
            return false;
        }
        !g.map.tiles.iter().any(|(pos, tile)| {
            tile.resource == Some(metal)
                && g.players[pid].explored.contains(pos)
                && match tile.owner_city.and_then(|id| g.cities.get(&id)) {
                    Some(city) => !g.is_at_war(pid, city.owner),
                    None => {
                        use super::FRONTIER_LOYALTY_RADIUS;
                        !tile.flooded
                            && !tile.submerged
                            && !g.rules.is_water(tile)
                            && g.rules.is_passable(tile)
                            && (g.cities.values().any(|city| {
                                city.owner == pid
                                    && g.wdist_capped(city.pos, *pos, FRONTIER_LOYALTY_RADIUS)
                                        <= FRONTIER_LOYALTY_RADIUS
                            }) || self.settler_targets.iter().any(|(&uid, &site)| {
                                g.wdist_capped(site, *pos, 3) <= 3
                                    && g.units.get(&uid).is_some_and(|unit| {
                                        unit.owner == pid
                                            && unit.kind == "settler"
                                            && g.wdist_capped(
                                                unit.pos,
                                                site,
                                                FRONTIER_LOYALTY_RADIUS,
                                            ) <= FRONTIER_LOYALTY_RADIUS
                                    })
                                    && g.route_distance(uid, site, 0).is_some_and(|steps| {
                                        steps <= FRONTIER_LOYALTY_RADIUS as usize
                                    })
                            }))
                    }
                }
        })
    }

    /// The forced research goal while the breakthrough is still missing.
    /// Consumed by `advanced_research`, which walks the cheapest legal step
    /// toward it.
    ///
    /// ⚠ Keyed off the technology, not off [`AirSurgePhase::Beeline`]. A
    /// counter appointed into a running war sits in `Exploit` from its first
    /// turn and still needs research before its wing can answer the invasion.
    /// A nearer standing-army upgrade can temporarily take priority; the air
    /// goal retires when the breakthrough technology lands.
    pub(crate) fn air_surge_research_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if self.native_duel_air_research_has_no_fuel(g, pid) {
            return None;
        }
        let lane_beeline = self.air_surge_lane_beeline(g, pid);
        if self.air_surge_plan.is_none()
            && !lane_beeline
            && !self.domination_air_readiness_active(g, pid)
        {
            // Native 20260922T054400Z reached Ballistics and Education but
            // chased later ground upgrades until a Culture loss at turn 191,
            // without Industrialization. Preparation cannot require that
            // industrial branch and leave every choice that reaches it to
            // optional scoring. Once the first industrial ranged upgrade and
            // Universities are unlocked, finish this one economic milestone.
            // Existing appointments and the post-industrial air policy keep
            // their nearer-upgrade rules; immediate defence and fuel still win.
            let techs = &g.players[pid].techs;
            if !self.air_surge_2
                || !self.surge_plays_domination(g)
                || !techs.contains(&crate::name!("education"))
                || !techs.contains(&crate::name!("ballistics"))
                || techs.contains(&crate::name!("industrialization"))
                || techs.contains(&Name::new(AIR_SURGE_GOAL_TECH))
                || g.player_city_ids(pid).len() < 2
                || self.threatened_city(g, pid).is_some()
                || self.standing_army_fuel_goal(g, pid).is_some()
            {
                return None;
            }
            let research =
                (Self::war_remaining_research_cost(g, pid, crate::name!("industrialization"))
                    / Self::war_science_per_turn(g, pid))
                .ceil() as u32;
            return (g
                .turn
                .saturating_add(research)
                .saturating_add(g.standard_duration(AIR_SURGE_ENDGAME_RESERVE))
                < g.max_turns)
                .then_some("industrialization");
        }
        // Native King run 20260921T110313Z kept Crossbowmen and Trebuchets
        // through Flight while a nine-tech air appointment owned research.
        // Keep that appointment, but let a nearer upgrade for the standing
        // army interrupt its beeline during a major war. The modernization
        // helper requires at least two units and releases the slot as soon
        // as their immediate successor is unlocked. Finish the last air tech
        // rather than interrupting the breakthrough at the end of the chain.
        // The live King surge upgraded its tank line through Composites, then
        // let another ground upgrade take research through Combined Arms and
        // Nuclear Fission. The war ended before Advanced Flight was touched.
        // One immediate modernization is useful; chaining a second one turns
        // an appointed air package into an endless ground-tech queue.
        //
        // ★★★ A DOMINATION SEAT YIELDS ONLY TO A THREATENED HOME. Live King
        // 20260930T211803Z appointed the surge at turn 78 (twelve techs out),
        // then spent turns 92-111 on Engineering, Machinery, Construction,
        // Military Engineering, Gunpowder, Metal Casting and Ballistics: seven
        // "modernize the army at war" techs, none of them on the 24-tech
        // Advanced Flight chain. The Portugal war they modernized for took
        // no city and ended in our own stalled-war peace offer. The Bomber
        // landed at turn 145, about twenty turns late. For a Domination seat
        // the wing is the modernization, so the ground ladder only interrupts
        // it to defend a home city.
        let domination_beeline = self.surge_plays_domination(g)
            && (self.air_surge_plan.is_some() || lane_beeline)
            && self.threatened_city(g, pid).is_none();
        if self.air_surge_2
            && !domination_beeline
            && Self::air_surge_missing_techs(g, pid) > 1
            && !g.players[pid].techs.contains(&crate::name!("composites"))
            && self.wartime_modernization_tech(g, pid).is_some_and(|goal| {
                let supplied_air = self.surge_plays_domination(g)
                    && self.air_surge_metal_ready(g, pid)
                    && self.threatened_city(g, pid).is_none()
                    && Self::air_surge_upgrade_lacks_fuel(g, pid, goal);
                !supplied_air
                    && Self::war_remaining_research_cost(g, pid, goal)
                        < Self::war_remaining_research_cost(g, pid, Name::new(AIR_SURGE_GOAL_TECH))
            })
        {
            return None;
        }
        (!g.players[pid]
            .techs
            .contains(&Name::new(AIR_SURGE_GOAL_TECH)))
        .then_some(AIR_SURGE_GOAL_TECH)
    }

    /// Keep a ready version-two wing with the open foothold the land planner
    /// has selected from this untouched siege. This is the existing capture
    /// opportunity predicate, not a fresh ranking of every enemy city.
    fn air_surge_follow_open_foothold(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if !self.air_surge_2
            || !self.surge_plays_domination(g)
            || plan.strategy != GrandStrategy::Conquest
            || plan.threatened_city.is_some()
            || !self.air_surge_status.wing_ready()
            || !self.air_surge_status.escort_ready()
            || self.air_surge_status.denial_elsewhere
        {
            return;
        }
        let Some(mut next) = self.air_surge_plan.clone().filter(|surge| {
            matches!(surge.phase, AirSurgePhase::Strike | AirSurgePhase::Exploit)
                && plan.target_player == Some(surge.target_player)
        }) else {
            return;
        };
        let Some(city) = plan.target_city.and_then(|cid| g.cities.get(&cid)) else {
            return;
        };
        if city.id == next.objective_city
            || city.owner != next.target_player
            || !g.is_at_war(pid, city.owner)
            || self.air_surge_suppression_city(g, pid, next.target_player)
                == Some(next.objective_city)
            || self.capture_opportunity_city(g, pid, next.objective_city, plan.strategy)
                != Some(city.id)
            || !Self::air_surge_in_range(g, pid, city.pos)
            || !self.army_reaches_staging(g, pid, city.owner, city.pos)
        {
            return;
        }
        next.objective_city = city.id;
        next.objective_pos = city.pos;
        let status = self.air_surge_status(g, pid, &next);
        if !status.wing_ready() || !status.escort_ready() || status.denial_elsewhere {
            return;
        }
        think!(self.journal(), Military, Strategy,
               "The ready air surge follows the open foothold at {}", city.name;
               "the land capture predicate selected this city of the same rival; wing and army keep one objective";
               city.pos);
        self.air_surge_plan = Some(next);
        self.air_surge_status = status;
    }

    /// Once the package is ready the surge owns the grand strategy. An
    /// appointment made during an existing war enters Exploit immediately,
    /// even with no bombers, so readiness must gate that phase too. Otherwise it abandons a live ground siege for an
    /// air objective the wing cannot yet attack.
    pub(crate) fn apply_air_surge_to_strategy(
        &mut self,
        g: &Game,
        pid: usize,
        plan: &mut StrategicPlan,
    ) {
        // Reconcile this narrow land choice before the appointment can erase
        // it. The ordinary adoption pass runs after this overlay and skips a
        // ready wing, which otherwise leaves no opportunity to make the handoff.
        self.air_surge_follow_open_foothold(g, pid, plan);
        let Some(surge) = &self.air_surge_plan else {
            return;
        };
        if !matches!(surge.phase, AirSurgePhase::Strike | AirSurgePhase::Exploit)
            || self.air_surge_status.denial_elsewhere
            || (surge.phase == AirSurgePhase::Exploit
                && !((self.air_surge_status.wing_ready() && self.air_surge_status.escort_ready())
                    || self.air_surge_status.metal_grab_ready))
        {
            return;
        }
        // The plan already aims at the city that stops the rival's victory:
        // the surge does not trade it for a softer one. Live King
        // 2026-10-03T135713Z had Gwangju, Korea's Spaceport, as the land
        // objective at turn 217; the surge appointed against Sangju at 218
        // overwrote it at 219, the army sat on Sangju to the end, and Korea
        // flew all four launches between turns 220 and 230.
        if let Some(current) = plan
            .target_city
            .filter(|city| *city != surge.objective_city)
        {
            if let Some(owner) = g.cities.get(&current).map(|city| city.owner) {
                if owner != pid && self.air_surge_suppression_city(g, pid, owner) == Some(current) {
                    return;
                }
            }
        }
        // `capital-prey-opens-a-front-2`: a collapsed rival's capital the plan
        // already aims at is not traded for the wing's objective either; in
        // game 111 the surge's Persia overrode every campaign while Spain held
        // 49 military beside 1,080.
        if self.capital_prey_opens_a_front_2
            && plan.target_player.is_some_and(|rival| {
                rival != surge.target_player
                    && self.capital_prey_beside_the_front(g, pid, None).0 == Some(rival)
            })
        {
            return;
        }
        if plan.strategy != GrandStrategy::Recovery {
            plan.strategy = GrandStrategy::Conquest;
            plan.target_player = Some(surge.target_player);
            plan.target_city = Some(surge.objective_city);
        }
    }

    /// The short sortie window paid for by the wing's own declaration.
    /// Recovery still runs the home army. This only identifies which walls
    /// the local wing had assembled to open before the strategic overlay.
    pub(super) fn declared_air_opening_city(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<u32> {
        let surge = self.air_surge_plan.as_ref()?;
        let declared = surge.declared_turn?;
        if !self.air_surge_2
            || !self.surge_plays_domination(g)
            || surge.phase != AirSurgePhase::Exploit
            || g.turn.saturating_sub(declared) >= 3
            || g.turn < declared
            || self.air_surge_status.denial_elsewhere
            || !matches!(
                plan.strategy,
                GrandStrategy::Conquest | GrandStrategy::Recovery
            )
            || !g.is_at_war(pid, surge.target_player)
        {
            return None;
        }
        let city = g.city_at(surge.objective_pos)?;
        if g.cities[&city].owner != surge.target_player {
            return None;
        }
        if let Some(other) = plan.target_city.filter(|other| *other != city) {
            if let Some(owner) = g.cities.get(&other).map(|other| other.owner) {
                if owner != pid
                    && (self.air_surge_suppression_city(g, pid, owner) == Some(other)
                        || (g.cities[&other].is_capital
                            && g.cities[&other].wall_hp <= 0
                            && g.cities[&other].hp <= 40))
                {
                    return None;
                }
            }
        }
        Some(city)
    }

    /// The city whose capture stops `rival`'s victory (its Spaceport, holy
    /// city or Theatre Square), read as `assess` reads it: the rival's own
    /// lane first, then its launch chain.
    fn air_surge_suppression_city(&self, g: &Game, pid: usize, rival: usize) -> Option<u32> {
        let pressure = self.rival_victory_pressure(g, rival);
        self.victory_suppression_city(g, pid, rival, pressure)
            .or_else(|| {
                (pressure.strategy != GrandStrategy::Science)
                    .then(|| {
                        let launches = super::VictoryFocus {
                            strategy: GrandStrategy::Science,
                            progress: Self::science_launch_progress(g, rival),
                        };
                        self.victory_suppression_city(g, pid, rival, launches)
                    })
                    .flatten()
            })
    }

    /// `air-surge-2`, Domination lane: until the wing is ready to fly, it
    /// adopts the land campaign's objective when that city lies under its
    /// reach, so wing and army converge on one city.
    ///
    /// ★★ TWO OBJECTIVES, ONE ARMY. Live King 20261001T010043Z appointed the
    /// surge against Warsaw at turn 96 while the land campaign marched on
    /// Kraków, and a ready wing's objective overrides the campaign's: the army
    /// would have turned around on the day its air support arrived. A wing
    /// already flying keeps its objective (it is the campaign's then); a
    /// starved one keeps its metal; a counter-surge adopts only a city of the
    /// rival it is already fighting.
    pub(crate) fn air_surge_adopt_campaign(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if !self.air_surge_2 || !self.surge_plays_domination(g) {
            return;
        }
        let Some(surge) = self.air_surge_plan.as_ref() else {
            return;
        };
        if self.air_surge_status.wing_ready()
            || self.air_surge_metal_starved(g, pid)
            || plan.strategy == GrandStrategy::Recovery
        {
            return;
        }
        let Some(city) = plan.target_city.and_then(|cid| g.cities.get(&cid)) else {
            return;
        };
        let fought = surge.declared_turn.is_some() || surge.opened_at_war;
        if city.pos == surge.objective_pos
            || city.owner == pid
            || g.players
                .get(city.owner)
                .is_none_or(|owner| !owner.alive || !owner.is_major())
            || (fought && city.owner != surge.target_player)
            || (!g.is_at_war(pid, city.owner) && !self.campaign_target_legal(g, pid, city.owner))
            || !Self::air_surge_in_range(g, pid, city.pos)
            || !self.army_reaches_staging(g, pid, city.owner, city.pos)
        {
            return;
        }
        let mut next = surge.clone();
        next.target_player = city.owner;
        next.objective_city = city.id;
        next.objective_pos = city.pos;
        next.opened_at_war = g.is_at_war(pid, city.owner);
        if self.journal().wants(crate::reasoning::Level::Strategy) {
            think!(self.journal(), Military, Strategy,
                   "The air surge joins the campaign on {}", city.name;
                   "the land army is already aimed there; one objective for wing and army");
        }
        self.air_surge_plan = Some(next);
    }

    /// On large No-Barbarians planning boards, non-Domination Spaceport cities
    /// stay dedicated to the Space Race rather than being hijacked by air-surge
    /// Aerodromes or Bombers; other productive cities still build the air wing.
    fn air_surge_skips_spaceport_city(&self, g: &Game, cid: u32) -> bool {
        self.large_no_barbarians_planning_game(g)
            && g.victory_conditions.science
            && self.active_victory_target(g) != Some(VictoryTarget::Domination)
            && (Self::city_has_spaceport_commitment(g, cid)
                || g.cities.get(&cid).is_some_and(|city| {
                    city.queue.iter().any(|item| Self::space_race_item(g, item))
                }))
    }

    /// A queue is still a requirement until it finishes. Exclude this city's
    /// committed item from its own quota, while other cities continue to count
    /// it as supplied. Recount from the board because the governor may already
    /// have changed another city's queue during this production pass.
    pub(crate) fn air_surge_city_production_value(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        turns: f64,
    ) -> Option<f64> {
        if self.air_surge_skips_spaceport_city(g, cid) {
            return None;
        }
        let Some(plan) = self.air_surge_plan.as_ref() else {
            return self.domination_air_readiness_value(g, pid, cid, item, turns);
        };
        // Only a district can take the last airfield slot, and the wing
        // itself can value only a field, a Bomber or a land escort.
        if !matches!(
            item,
            Item::District { .. } | Item::Unit { .. } | Item::Formation { .. }
        ) || self.air_surge_city_too_slow(g, pid, cid, item, &[])
        {
            return None;
        }
        let mut status = self.air_surge_production_framed(g, pid, plan);
        if status.aerodromes_committed == 0 && self.air_surge_reserves_field_slot(g, pid, cid, item)
        {
            return Some(-10_000.0);
        }
        if g.cities
            .get(&cid)
            .is_some_and(|city| city.owner == pid && city.queue.first() == Some(item))
        {
            match item {
                Item::District { district, .. }
                    if Self::air_surge_field(g, pid)
                        .is_some_and(|field| g.district_family(*district) == field) =>
                {
                    // The reservation can also appoint one faster alternative
                    // to a slow base. Keep that second field through review
                    // until the launch wing is committed; never subsidize a
                    // third field or a fresh candidate in another city.
                    let launch_base = status.aerodromes_committed <= 2
                        && status.metal_ready()
                        && status.bombers_committed < AIR_SURGE_LAUNCH_BOMBERS;
                    if status.aerodromes_committed == 1 || launch_base {
                        return Some(AIR_SURGE_AERODROME_VALUE - turns * 8.0);
                    }
                }
                Item::Unit { unit } | Item::Formation { unit, .. } => {
                    if Self::air_surge_is_bomber(g, *unit) {
                        status.bombers_committed = status.bombers_committed.saturating_sub(1);
                    } else if Self::air_surge_body_ready_kind(g, pid, *unit, plan.body_unit) {
                        status.bodies_committed = status.bodies_committed.saturating_sub(1);
                    }
                }
                _ => {}
            }
        }
        self.air_surge_package_value(g, pid, item, turns, status)
    }

    /// Keep one productive city's last specialty slot available while the
    /// appointed wing is still waiting for its airfield technology.
    pub(super) fn air_surge_reserves_field_slot(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
    ) -> bool {
        let Item::District { district, pos } = item else {
            return false;
        };
        if !self.surge_plays_domination(g) {
            return false;
        }
        let Some(field) = Self::air_surge_field(g, pid) else {
            return false;
        };
        // The item and the city's slots are a few reads. Finding the city that
        // keeps the slot prices the danger to every one.
        Self::air_surge_field_slot_item(g, pid, cid, *district, *pos, field)
            && self.air_surge_field_slot_framed(g, pid, field) == Some(cid)
    }

    /// The city that keeps its last slot for the airfield, if the wing still
    /// waits for one: through the scoring batch's frame, which asks it for one
    /// district of the menu after another.
    fn air_surge_field_slot_framed(&self, g: &Game, pid: usize, field: Name) -> Option<u32> {
        let kept = self
            .air_surge_status_frame
            .borrow()
            .and_then(|batch| batch.field_slot);
        kept.unwrap_or_else(|| {
            let slot = self
                .air_surge_waits_for_its_field(g, pid)
                .then(|| self.air_surge_field_slot_city(g, pid, field))
                .flatten();
            if let Some(batch) = self.air_surge_status_frame.borrow_mut().as_mut() {
                batch.field_slot = Some(slot);
            }
            slot
        })
    }

    fn air_surge_waits_for_its_field(&self, g: &Game, pid: usize) -> bool {
        self.air_surge_plan.as_ref().map_or_else(
            || {
                self.domination_air_readiness_active(g, pid)
                    && Self::domination_air_readiness_counts(g, pid).0 == 0
            },
            |plan| {
                self.air_surge_production_framed(g, pid, plan)
                    .aerodromes_committed
                    == 0
            },
        )
    }

    fn air_surge_field_slot_item(
        g: &Game,
        pid: usize,
        cid: u32,
        district: Name,
        pos: Pos,
        field: Name,
    ) -> bool {
        if g.district_family(district) == g.district_family(field)
            // A first Campus supplies the research needed to reach the
            // aircraft; reserving a slot must not delay that prerequisite.
            || g.district_family(district) == crate::name!("campus")
            || !g.rules.districts[district].specialty
            || g.map
                .get(pos)
                .is_some_and(|tile| tile.district_foundation.is_some())
        {
            return false;
        }
        Self::air_surge_city_needs_field_slot(g, pid, cid)
    }

    fn air_surge_city_needs_field_slot(g: &Game, pid: usize, cid: u32) -> bool {
        let Some(city) = g.cities.get(&cid).filter(|city| city.owner == pid) else {
            return false;
        };
        let used = g.city_specialty_district_count(city)
            + city
                .owned_tiles
                .iter()
                .filter_map(|pos| g.map.tiles[pos].district_foundation.as_ref())
                .filter(|foundation| g.rules.districts[foundation.district].specialty)
                .count();
        used + 1 >= g.city_specialty_district_capacity(city)
    }

    fn air_surge_field_slot_city(&self, g: &Game, pid: usize, field: Name) -> Option<u32> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        // district_sites checks terrain and remaining capacity even before
        // Flight is known. Reserve only a city that can actually host a field.
        let threatened = self.threatened_city(g, pid);
        g.player_city_ids(pid)
            .into_iter()
            .filter(|candidate| Some(*candidate) != threatened)
            .filter(|candidate| !g.district_sites(*candidate, field).is_empty())
            .max_by(|a, b| {
                g.city_yields(*a)
                    .production
                    .total_cmp(&g.city_yields(*b).production)
                    .then_with(|| b.cmp(a))
            })
    }

    fn air_surge_package_value(
        &self,
        g: &Game,
        pid: usize,
        item: &Item,
        turns: f64,
        status: AirSurgeProduction,
    ) -> Option<f64> {
        let plan = self.air_surge_plan.as_ref()?;
        match item {
            Item::District { district, .. }
                if Self::air_surge_field(g, pid)
                    .is_some_and(|field| g.district_family(*district) == field) =>
            {
                // One airfield is the whole requirement: the Bomber is trained
                // in the city that holds it and rebases from there at twice
                // its movement.
                (status.aerodromes_committed == 0)
                    .then_some(AIR_SURGE_AERODROME_VALUE - turns * 8.0)
            }
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                if Self::air_surge_is_bomber(g, *unit) {
                    let missing = status.bomber_goal.saturating_sub(status.bombers_committed);
                    (missing > 0).then_some(
                        AIR_SURGE_BOMBER_VALUE + AIR_SURGE_SCARCITY_STEP * missing as f64
                            - turns * 8.0,
                    )
                } else if (status.metal_ready() || self.air_surge_metal_grab(g, pid, plan))
                    && Self::air_surge_body_ready_kind(g, pid, *unit, plan.body_unit)
                {
                    let missing = AIR_SURGE_BODIES.saturating_sub(status.bodies_committed);
                    (missing > 0).then_some(
                        AIR_SURGE_BODY_VALUE + AIR_SURGE_SCARCITY_STEP * missing as f64
                            - turns * 8.0,
                    )
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Turns this city needs for `item`, at its current production.
    fn air_surge_item_turns(g: &Game, pid: usize, cid: u32, item: &Item) -> f64 {
        g.item_remaining_cost_for_city(pid, cid, item)
            / (g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item)))
                .max(0.1)
    }

    /// The airfield or Bomber this package item is, if it is one.
    pub(super) fn air_surge_slow_sensitive(g: &Game, pid: usize, item: &Item) -> bool {
        match item {
            Item::District { district, .. } => Self::air_surge_field(g, pid)
                .is_some_and(|field| g.district_family(*district) == field),
            Item::Unit { unit } | Item::Formation { unit, .. } => {
                Self::air_surge_is_bomber(g, *unit)
            }
            _ => false,
        }
    }

    /// The fastest any of our cities could deliver an item of `item`'s kind,
    /// at its current production rate. `None` when no city can.
    fn air_surge_fastest_rate(
        g: &Game,
        pid: usize,
        item: &Item,
        held: &[Option<u32>],
    ) -> Option<f64> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        let mut rates: Vec<(f64, u32)> = g
            .player_city_ids(pid)
            .into_iter()
            .filter(|cid| !held.contains(&Some(*cid)))
            .map(|cid| {
                (
                    g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item)),
                    cid,
                )
            })
            .collect();
        rates.sort_by_shared(|left, right| right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));
        rates
            .into_iter()
            .find(|(_, cid)| match item {
                // The fastest city with room to place the district: a city
                // that cannot raise the field must not make the rest "slow".
                Item::District { district, .. } => {
                    let family = g.district_family(*district);
                    g.producible_items(pid, *cid).iter().any(|candidate| {
                        matches!(candidate, Item::District { district, .. }
                                 if g.district_family(*district) == family)
                    })
                }
                _ => g.can_produce(pid, *cid, item),
            })
            .map(|(rate, _)| rate)
    }

    /// `air-surge-2`, Domination lane: whether this city is much slower at an
    /// airfield or a Bomber than the empire's fastest city.
    ///
    /// ★★★ THE FIRST IDLE QUEUE TOOK THE AIRFIELD. Live King 20261001T000033Z
    /// started the surge's first Aerodrome in Nueva Barcelona at 34 turns,
    /// then added Maracaibo (13) and Caracas (5) as "faster alternatives", and
    /// trained its first Bomber in Maracaibo at 26 turns while Caracas built
    /// one in 7. The package claimed whichever city was free, and the
    /// governor prices a 34-turn airfield at 8,128, far above anything else
    /// that city could build. A slow city now leaves these two items to the
    /// fast one; [`Self::air_surge_fast_claim`] switches that city to them.
    fn air_surge_city_too_slow(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        held: &[Option<u32>],
    ) -> bool {
        if !self.air_surge_2
            || !self.surge_plays_domination(g)
            || !Self::air_surge_slow_sensitive(g, pid, item)
        {
            return false;
        }
        let Some(fastest) = Self::air_surge_fastest_rate(g, pid, item, held) else {
            return false;
        };
        let rate = g.city_production_for_item(cid, item) * g.item_prod_mult(pid, cid, Some(item));
        let cost = g.item_remaining_cost_for_city(pid, cid, item);
        let here = cost / rate.max(0.1);
        let there = g.item_cost_for_city(pid, cid, item) / fastest.max(0.1);
        here > there * AIR_SURGE_SLOW_FACTOR + AIR_SURGE_SLOW_SLACK
    }

    /// Bogotá's first T9 Emperor Aerodrome went on one-metre lowland at t130,
    /// flooded by t164 and submerged by t172. Six sites on the same native
    /// menu were above the flood bands. Once the fast claim has chosen a
    /// city, keep its assignment but avoid a vulnerable fresh position when
    /// another host-offered plot is no farther from the chosen operation.
    fn air_surge_safer_native_field(
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        objective: Pos,
    ) -> Option<Item> {
        let Item::District { district, pos } = *item else {
            return None;
        };
        let sites = g.host_district_plots.get(&cid)?.get(&district)?;
        let city = &g.cities[&cid];
        let start = g.map.get(pos)?;
        let family = g.district_family(district);
        if !sites.contains(&pos)
            || (start.coastal_lowland == 0 && !start.flooded && !start.submerged)
            || (city.buildings.contains(&crate::name!("flood_barrier"))
                && !city
                    .pillaged_buildings
                    .contains(&crate::name!("flood_barrier")))
            || city
                .districts
                .keys()
                .any(|key| g.district_family(*key) == family)
            || city.owned_tiles.iter().any(|at| {
                g.map
                    .get(*at)
                    .and_then(|tile| tile.district_foundation.as_ref())
                    .is_some_and(|f| g.district_family(f.district) == family)
            })
        {
            return None;
        }
        let before = g.wdist(pos, objective);
        let safe = sites
            .iter()
            .copied()
            .filter(|next| {
                g.wdist(*next, objective) <= before
                    && g.map.get(*next).is_some_and(|tile| {
                        tile.coastal_lowland == 0
                            && !tile.flooded
                            && !tile.submerged
                            && tile.district_foundation.is_none()
                    })
                    && g.can_produce(
                        pid,
                        cid,
                        &Item::District {
                            district,
                            pos: *next,
                        },
                    )
            })
            .min_by_key(|next| (g.wdist(*next, objective), g.wdist(*next, pos), *next))?;
        Some(Item::District {
            district,
            pos: safe,
        })
    }

    /// `air-surge-2`, Domination lane: put the airfield (or, with one built,
    /// the next Bomber) in the fastest city that can take it, switching that
    /// city's queue when no idle city is competitive. Civilization VI banks
    /// the displaced item's progress, so the switch costs only time on it.
    fn air_surge_fast_claim(
        &mut self,
        g: &mut Game,
        pid: usize,
        plan: &AirSurge,
        wants_field: bool,
        held: &[Option<u32>],
    ) -> bool {
        if !self.air_surge_2 || !self.surge_plays_domination(g) {
            return false;
        }
        let cities = g.player_city_ids(pid);
        // The surge waits for its airfield from long before Flight. No menu has
        // one until then, and a whole menu is dear.
        if wants_field
            && !(cities.first()).is_some_and(|cid| {
                Self::air_surge_field(g, pid)
                    .is_some_and(|field| g.player_may_have_district_of(pid, *cid, field))
            })
        {
            return false;
        }
        let mut best: Option<(f64, u32, Item, f64)> = None;
        for cid in cities {
            if held.contains(&Some(cid)) || self.air_surge_skips_spaceport_city(g, cid) {
                continue;
            }
            let city = &g.cities[&cid];
            // A city already building part of the package keeps it.
            if city
                .queue
                .first()
                .is_some_and(|item| Self::air_surge_slow_sensitive(g, pid, item))
            {
                continue;
            }
            let wanted: Vec<Item> = if wants_field {
                let mut menu = g.producible_items(pid, cid);
                menu.retain(|item| {
                    matches!(item, Item::District { .. })
                        && Self::air_surge_slow_sensitive(g, pid, item)
                });
                menu
            } else {
                let bombers = g.matching_trainable_units(pid, cid, Self::is_bomber);
                bombers
                    .into_iter()
                    .map(|(unit, _)| Item::Unit { unit })
                    .collect()
            };
            for item in wanted {
                if !self.air_resource_item_preserves_wing(g, pid, cid, &item)
                    || self.air_surge_city_too_slow(g, pid, cid, &item, held)
                {
                    continue;
                }
                let turns = Self::air_surge_item_turns(g, pid, cid, &item);
                if best.as_ref().is_none_or(|(old, old_city, _, _)| {
                    turns < *old || (turns == *old && cid < *old_city)
                }) {
                    best = Some((turns, cid, item, turns));
                }
            }
        }
        let Some((_, city, mut item, mut turns)) = best else {
            return false;
        };
        if let Some(safer) =
            Self::air_surge_safer_native_field(g, pid, city, &item, plan.objective_pos)
        {
            let safer_turns = Self::air_surge_item_turns(g, pid, city, &safer);
            if safer_turns <= turns {
                item = safer;
                turns = safer_turns;
            }
        }
        // The fastest city that can actually take the item claims it, idle or
        // busy: the slow-city filter reads the empire's fastest rate, which
        // may belong to a city with no room for the district.
        if turns > g.max_turns.saturating_sub(g.turn) as f64 {
            return false;
        }
        let displaced = g.cities[&city].queue.first().cloned();
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return false;
        }
        self.air_surge_record_held_head(g, city, &item);
        if self.journal().wants(crate::reasoning::Level::Decision) {
            think!(self.journal(), Military, Decision,
                   "{} switches to {} for the air surge", g.cities[&city].name, Self::plain_item(&item);
                   "{turns:.0} turns in the empire's fastest city for it, displacing {}; the {} phase",
                   displaced.as_ref().map_or_else(|| "nothing".to_string(), Self::plain_item),
                   plan.phase.as_str());
        }
        self.air_surge_status = self.air_surge_status(g, pid, plan);
        true
    }

    /// Turns until the Bomber's technology lands at the empire's present
    /// science; zero once it is known.
    pub(crate) fn air_surge_research_eta(g: &Game, pid: usize) -> f64 {
        let goal = Name::new(AIR_SURGE_GOAL_TECH);
        if g.players[pid].techs.contains(&goal) {
            return 0.0;
        }
        Self::war_remaining_research_cost(g, pid, goal) / Self::war_science_per_turn(g, pid)
    }

    #[cfg(test)]
    pub(crate) fn air_surge_production(&mut self, g: &mut Game, pid: usize) -> bool {
        self.air_surge_production_keeping_defense(g, pid, None)
    }

    /// Claim one city queue for the next missing member of the package.
    ///
    /// The adaptive controller hands empty cities to `BasicAi::cities`, which
    /// never consults `production_value` at all — so without this the surge
    /// would price a Bomber nobody ever asked it about. Same claim discipline
    /// as `prioritize_envoy_infrastructure`: one idle, unthreatened queue per
    /// turn, and an exact no-op while the gene is off.
    pub(super) fn air_surge_production_keeping_defense(
        &mut self,
        g: &mut Game,
        pid: usize,
        confirmed_defense_city: Option<u32>,
    ) -> bool {
        if self.reserve_native_capital_fighter(g, pid, confirmed_defense_city)
            || self.reserve_native_capital_ground_cover(g, pid, confirmed_defense_city)
        {
            return true;
        }
        let air_cover_queue = self.native_capital_air_cover_queue(g, pid);
        if let Some(cid) = air_cover_queue {
            self.expedite_held_native_capital_ground_cover(g, pid, cid);
        }
        let Some(plan) = self.air_surge_plan.clone() else {
            return self.domination_air_readiness_production(
                g,
                pid,
                confirmed_defense_city.or(air_cover_queue),
            );
        };
        let threatened = self.threatened_city(g, pid);
        // The pre-diplomacy defense selection owns its city even if a peace
        // offer erased the threat on the planning clone. Live T9 Deity t146
        // switched Bogotá from an outer-defense repair to an 18-turn Bomber
        // during a siege, then asked for the repair again. Do not issue the
        // intervening order. Rank the other cities without the held city.
        // Multi-front sieges can also leave a second city damaged or actively
        // besieged outside the single `confirmed_defense_city` slot (live
        // Game 3 `p4` Barinas t202–205 ping-ponged `bomber <-> cuirassier` 11
        // times across 4 turns); keep every damaged or besieged city out of
        // the surge's comparison and claim so a safe city builds the wing.
        let mut held = vec![confirmed_defense_city, threatened, air_cover_queue];
        if self.plays_planning_rules() {
            for cid in g.player_city_ids(pid) {
                let city = &g.cities[&cid];
                let recently_struck =
                    city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 3;
                let damaged = city.hp < super::CITY_MAX_HP
                    || (recently_struck && city.wall_hp < g.city_max_wall_hp(city));
                let besieged = (self.base.garrison_under_fire
                    && self.base.besieged_city_item(g, pid, cid).is_some())
                    || self.native_emergency_item(g, pid, cid).is_some();
                if damaged || besieged || self.air_surge_skips_spaceport_city(g, cid) {
                    held.push(Some(cid));
                }
            }
        }
        let status = self.air_surge_status;
        let field = Self::air_surge_field(g, pid);
        let bomber = Self::air_surge_bomber(g, pid);
        // The airfield first: nothing else in the package can be trained
        // until one city holds it. Commit the two-plane launch wing, then
        // the two land capturers before filling the follow-through wing.
        let wants_field = status.aerodromes_committed < self.airfields_wanted(g, pid);
        let bomber_goal = self.air_wing_bomber_goal(g, pid);
        let wants_bomber = status.bombers_committed < bomber_goal;
        // A metal grab is taken by the ground package alone, so it trains
        // its bodies before any metal arrives.
        let wants_body = (status.metal_ready || self.air_surge_metal_grab(g, pid, &plan))
            && status.bodies_committed < AIR_SURGE_BODIES;
        let launch_wing_committed = status.bombers_committed >= AIR_SURGE_LAUNCH_BOMBERS;
        let launch_escort_missing = status.bodies_committed < AIR_SURGE_LAUNCH_BODIES;
        if !wants_field && !wants_bomber && !wants_body {
            return false;
        }
        if (wants_field || wants_bomber)
            && self.air_surge_fast_claim(g, pid, &plan, wants_field, &held)
        {
            return true;
        }
        // What follows is for an idle queue alone.
        let is_free = |cid: u32| g.cities[&cid].queue.is_empty() && !held.contains(&Some(cid));
        if !g.player_city_ids(pid).into_iter().any(is_free) {
            return false;
        }
        let launch_missing = AIR_SURGE_LAUNCH_BOMBERS.saturating_sub(status.bombers_committed);
        let wing_turns = |city| {
            let item = Item::Unit { unit: bomber? };
            let rate = (g.city_production_for_item(city, &item)
                * g.item_prod_mult(pid, city, Some(&item)))
            .max(0.1);
            Some(launch_missing as f64 * g.item_cost_for_city(pid, city, &item) / rate)
        };
        // A single slow base can monopolize the whole wing while the rest of
        // the empire trains escorts. Permit one faster alternative, including
        // its construction cost, before the launch wing is committed.
        let existing_wing_turns =
            (status.aerodromes_committed == 1 && status.metal_ready && launch_missing > 0)
                .then(|| {
                    g.player_city_ids(pid)
                        .into_iter()
                        .filter(|cid| {
                            field.is_some_and(|family| {
                                g.city_has_district_family(&g.cities[cid], family)
                                    || g.cities[cid].queue.iter().any(|item| {
                                        matches!(item, Item::District { district, .. }
                                        if g.district_family(*district) == family)
                                    })
                            })
                        })
                        .filter_map(|cid| {
                            let waiting = g.cities[&cid].queue.first().map_or(0.0, |item| {
                                g.item_remaining_cost_for_city(pid, cid, item)
                                    / (g.city_production_for_item(cid, item)
                                        * g.item_prod_mult(pid, cid, Some(item)))
                                    .max(0.1)
                            });
                            Some(waiting + wing_turns(cid)?)
                        })
                        .min_by(f64::total_cmp)
                })
                .flatten();
        // ★★ ONE AIRFIELD TRAINED THE WHOLE LAUNCH WING. Live King
        // 20261001T080758Z: Advanced Flight at turn 156, the only Aerodrome in
        // Bogota, Bombers out at 163 and 168 while Kaiapoi and Cartagena, each
        // within a fifth of Bogota's production, trained nothing for the wing.
        // `air-surge-2`: a second airfield raised during the beeline trains
        // half the launch wing beside the first. Before the Bomber is known,
        // neither base can start one until the research lands, so the second
        // field only has to stand by then.
        let parallel_deadline = (self.air_surge_2
            && status.aerodromes_committed == 1
            && status.metal_ready
            && launch_missing >= 2)
            .then(|| {
                let eta = Self::air_surge_research_eta(g, pid);
                let per_bomber = |city| Some(wing_turns(city)? / launch_missing as f64);
                g.player_city_ids(pid)
                    .into_iter()
                    .filter(|cid| {
                        field.is_some_and(|family| {
                            g.city_has_district_family(&g.cities[cid], family)
                                || g.cities[cid].queue.iter().any(|item| {
                                    matches!(item, Item::District { district, .. }
                                    if g.district_family(*district) == family)
                                })
                        })
                    })
                    .filter_map(|cid| {
                        let waiting = g.cities[&cid].queue.first().map_or(0.0, |item| {
                            g.item_remaining_cost_for_city(pid, cid, item)
                                / (g.city_production_for_item(cid, item)
                                    * g.item_prod_mult(pid, cid, Some(item)))
                                .max(0.1)
                        });
                        Some(waiting.max(eta) + wing_turns(cid)?)
                    })
                    .min_by(f64::total_cmp)
                    .map(|deadline| (deadline, eta, per_bomber))
            })
            .flatten();
        let parallel_share = launch_missing.div_ceil(2) as f64;
        let remaining = g.max_turns.saturating_sub(g.turn) as f64;
        let mut best: Option<(u8, f64, u32, String, Item, f64)> = None;
        for cid in g.player_city_ids(pid) {
            if !is_free(cid) {
                continue;
            }
            let production = g.city_yields(cid).production.max(0.1);
            for item in g.producible_items(pid, cid) {
                if !self.air_resource_item_preserves_wing(g, pid, cid, &item)
                    || self.air_surge_city_too_slow(g, pid, cid, &item, &held)
                {
                    continue;
                }
                let rank = match &item {
                    Item::District { district, .. }
                        if field.is_some_and(|family| g.district_family(*district) == family)
                            && (wants_field
                                || existing_wing_turns.is_some_and(|deadline| {
                                    let field_turns = g
                                        .item_remaining_cost_for_city(pid, cid, &item)
                                        / (production * g.item_prod_mult(pid, cid, Some(&item)))
                                            .max(0.1);
                                    wing_turns(cid).is_some_and(|wing| {
                                        field_turns + wing + f64::EPSILON < deadline
                                    })
                                })
                                || parallel_deadline.as_ref().is_some_and(
                                    |(deadline, eta, per_bomber)| {
                                        let field_turns = g
                                            .item_remaining_cost_for_city(pid, cid, &item)
                                            / (production
                                                * g.item_prod_mult(pid, cid, Some(&item)))
                                            .max(0.1);
                                        per_bomber(cid).is_some_and(|bomber| {
                                            field_turns.max(*eta)
                                                + parallel_share * bomber
                                                + f64::EPSILON
                                                < *deadline
                                        })
                                    },
                                )) =>
                    {
                        0
                    }
                    Item::Unit { unit } if wants_bomber && Self::air_surge_is_bomber(g, *unit) => {
                        if launch_wing_committed && launch_escort_missing && wants_body {
                            2
                        } else {
                            1
                        }
                    }
                    Item::Unit { unit }
                        if wants_body
                            && Self::air_surge_body_ready_kind(g, pid, *unit, plan.body_unit) =>
                    {
                        if launch_wing_committed && launch_escort_missing {
                            1
                        } else {
                            2
                        }
                    }
                    _ => continue,
                };
                let build_turns = g.item_remaining_cost_for_city(pid, cid, &item) / production;
                if build_turns > remaining + f64::EPSILON {
                    continue;
                }
                let key = format!("{item:?}");
                let candidate = (rank, build_turns, cid, key, item, build_turns);
                if best.as_ref().is_none_or(|old| {
                    (candidate.0, candidate.1, candidate.2, &candidate.3)
                        < (old.0, old.1, old.2, &old.3)
                }) {
                    best = Some(candidate);
                }
            }
        }
        let Some((_, _, city, _, item, build_turns)) = best else {
            return false;
        };
        if g.apply(
            pid,
            &Action::Produce {
                city,
                item: item.clone(),
            },
        )
        .is_err()
        {
            return false;
        }
        if Self::air_surge_slow_sensitive(g, pid, &item) {
            self.air_surge_record_held_head(g, city, &item);
        }
        if self.journal().wants(crate::reasoning::Level::Decision) {
            let city_name = g.cities[&city].name.clone();
            think!(self.journal(), Military, Decision,
                   "{} starts {} for the air surge", city_name, Self::plain_item(&item);
                   "{:.0} turns; the surge holds {}/{} bombers ({} to launch) and {}/{} {}s ({} to launch) in the {} phase",
                   build_turns,
                   self.air_surge_status.bombers, self.air_wing_bomber_goal(g, pid),
                   AIR_SURGE_LAUNCH_BOMBERS,
                   self.air_surge_status.bodies, AIR_SURGE_BODIES,
                   plain(plan.body_unit.as_str()), AIR_SURGE_LAUNCH_BODIES,
                   plan.phase.as_str());
        }
        self.air_surge_status = self.air_surge_status(g, pid, &plan);
        true
    }

    /// Own the diplomatic end of the surge. Returning `true` means the
    /// appointment consumed the war-opening decision this turn, even when it
    /// deliberately held.
    /// An urgent Culture denial can start with an actual infrastructure sortie
    /// while the capture force travels. Require the tactical planner itself to
    /// choose a Theater Square strike after a legal declaration, not merely an
    /// aircraft somewhere in the empire.
    pub(super) fn urgent_culture_air_opening_ready(
        &self,
        g: &Game,
        pid: usize,
        target: usize,
        plan: &StrategicPlan,
    ) -> bool {
        if !self.surge_plays_domination(g)
            || plan.strategy != GrandStrategy::Conquest
            || plan.target_player != Some(target)
            || plan.threatened_city.is_some()
            || self.threatened_city(g, pid).is_some()
            || g.is_at_war(pid, target)
        {
            return false;
        }
        let pressure = self.rival_victory_pressure(g, target);
        if pressure.strategy != GrandStrategy::Culture
            || !self.victory_pressure_is_urgent(g, target, pressure)
        {
            return false;
        }
        let Some(opening) = self.preferred_war_opening(g, pid, target) else {
            return false;
        };
        if !matches!(
            opening,
            Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. }
        ) {
            return false;
        }
        let mut forecast = g.speculative_clone();
        if forecast.apply(pid, &opening).is_err() {
            return false;
        }
        for uid in forecast.player_unit_ids(pid) {
            let unit = &forecast.units[&uid];
            if unit.hp < 80
                || unit.moves_left <= 0.0
                || unit.attacks_left == 0
                || !forecast.rules.units[unit.kind].siege
                || forecast.rules.units[unit.kind].domain.as_deref() != Some("air")
            {
                continue;
            }
            let Some(action @ Action::AirPillage { target: pos, .. }) =
                self.advanced_air_action(&forecast, pid, uid, plan)
            else {
                continue;
            };
            let Some(tile) = forecast.map.get(pos) else {
                continue;
            };
            if !tile
                .owner_city
                .and_then(|cid| forecast.cities.get(&cid))
                .is_some_and(|city| city.owner == target)
                || !tile
                    .district
                    .is_some_and(|district| forecast.district_family(district) == "theater_square")
                || self.air_pillage_value(&forecast, pid, uid, pos) <= 0.0
            {
                continue;
            }
            let mut sortie = forecast.speculative_clone();
            if sortie.apply(pid, &action).is_ok()
                && sortie
                    .units
                    .get(&uid)
                    .is_some_and(|survivor| survivor.hp >= 60)
            {
                return true;
            }
        }
        false
    }

    /// Whether our military already stands at
    /// [`AIR_SURGE_GROUND_RELEASE_RATIO`] times the target's, so the ground
    /// campaign need not wait for the wing.
    pub(crate) fn air_surge_ground_overwhelms(g: &Game, pid: usize, target: usize) -> bool {
        g.military_power(pid) >= AIR_SURGE_GROUND_RELEASE_RATIO * g.military_power(target).max(1.0)
    }

    pub(crate) fn air_surge_opening(&mut self, g: &mut Game, pid: usize, target: usize) -> bool {
        let Some(plan) = self
            .air_surge_plan
            .as_ref()
            .filter(|plan| plan.target_player == target)
            .cloned()
        else {
            return false;
        };
        if g.is_at_war(pid, target) {
            // There is no declaration left to accelerate. Keep the wing's
            // research and production while ordinary wartime layers act,
            // whether the surge joined this war or declared it itself.
            return false;
        }
        // `air-surge-strikes-through-urgency`: a wing ready to strike answers
        // the clock itself. Releasing it hands the war to the ordinary
        // declaration, which waits on a ground army staged at the surge's
        // objective. Live King civvis-20261005T080337Z (game 111) reached
        // Strike on Persia, an urgent rival at parity, by turn 185, then held
        // "the army has not finished staging" every turn to 200 with no Siege
        // row on the board, and declared no war all game (diagnosed by -60).
        if self.urgent_victory_threat(g, target)
            && !(self.air_surge_strikes_through_urgency && plan.phase == AirSurgePhase::Strike)
        {
            // Denial may need the staged ground army before the wing is
            // ready. Release the declaration hold without throwing away its
            // research and production. Ordinary diplomacy still checks the
            // army, treasury, and peace deadline before opening this war.
            if self.surge_plays_domination(g) && self.threatened_city(g, pid).is_none() {
                return false;
            }
            self.record_air_surge_abort(g, "victory denial superseded the surge");
            self.conquest_surge_appointed = None;
            self.air_surge_plan = None;
            self.air_surge_status = AirSurgeStatus::default();
            return false;
        }
        // A ground army that already overwhelms the surge's target does not
        // wait for the wing. Live King civvis-20261003T040354Z held Rome at
        // peace from turn 91 with 805 power against 95 ("power 11.22× theirs"
        // for Ravenna) because every phase before Strike spent the turn's
        // war-opening decision on nothing, and the wing of game 15 arrived at
        // turns 163-168. The ordinary declaration still checks the staged
        // army, the treasury and the peace deadline; the wing keeps its
        // research and production and joins the war when it is ready.
        if plan.phase != AirSurgePhase::Strike
            && self.surge_plays_domination(g)
            && self.threatened_city(g, pid).is_none()
            && Self::air_surge_ground_overwhelms(g, pid, target)
        {
            return false;
        }
        // A wing still being researched is many turns away, too far to hold a
        // ground war for. Live King civvis-20261003T100536Z appointed the surge
        // at turn 120 with Advanced Flight eight techs out, while the campaign
        // on Carthage had been aimed since turn 111 at 1.7-1.9 times
        // Phoenicia's power. Every Beeline turn spent the war-opening decision
        // on nothing, and a dozen bodies stood "going nowhere" for 13-38
        // turns. The ordinary declaration still checks the staged army, the
        // campaign bill, the treasury and the peace deadline. The wing keeps
        // its research and production and joins the war through
        // `air_surge_join_declared_war`. The hold resumes in Arm, when the
        // bombers are being built.
        if plan.phase == AirSurgePhase::Beeline
            && self.surge_plays_domination(g)
            && self.threatened_city(g, pid).is_none()
        {
            return false;
        }
        // `surge-arm-yields-to-the-capture`: an arming wing does not hold a
        // ground war whose corps forecasts a capture. `false` with the gene
        // off. See `advanced/surge_arm_yields_to_the_capture.rs`.
        if self.surge_arm_yields_to_the_capture(g, pid, target, plan.phase) {
            return false;
        }
        if plan.phase != AirSurgePhase::Strike {
            // Denounce while the wing is being built, so the Formal War clock
            // and the buildout run together. The casus belli itself is never
            // exercised before the package is ready.
            // `score-seat-keeps-friends`: not on a Score seat, but on the
            // campaign's own target.
            if plan.phase == AirSurgePhase::Arm
                && !self.score_friends_hold_the_denouncement(g, target)
            {
                if let Some(action @ Action::Denounce { .. }) =
                    self.preferred_war_opening(g, pid, target)
                {
                    if let Some((ours, theirs)) =
                        self.native_unready_air_denouncement(g, pid, &plan)
                    {
                        think!(self.journal(), Military, Detail,
                            "Holding the air surge's denouncement of {}", g.players[target].civ;
                            "{ours:.0} power against {theirs:.0}; the launch wing is not funded and ready by the Formal War window");
                    } else {
                        let _ = g.apply(pid, &action);
                    }
                }
            }
            return true;
        }
        // Phase is recomputed at turn start; a deal or a loss earlier this
        // turn can have changed the board, so the gate is repeated here.
        let status = self.air_surge_status(g, pid, &plan);
        let metal_grab = self.air_surge_metal_grab_ready(g, pid, &plan, &status);
        if !((status.wing_ready() && status.escort_ready()) || metal_grab)
            || self.threatened_city(g, pid).is_some()
        {
            return true;
        }
        let Some(action) = self.preferred_war_opening_ungated(g, pid, target) else {
            return true;
        };
        let declares = matches!(
            action,
            Action::DeclareWar { .. } | Action::DeclareWarWithCasusBelli { .. }
        );
        if declares
            && self.declaration_lacks_a_capture(g, pid, target)
            && !(status.metal_ready
                && !status.denial_elsewhere
                && self.air_surge_proves_capture(g, pid, &plan, &action))
        {
            return true;
        }
        // `air-surge-needs-the-edge`: the declaration also needs the edge a
        // staged war needs; short of it the turn's war-opening decision is
        // spent holding. Never with the gene off. See
        // `advanced/air_surge_needs_the_edge.rs`.
        if declares && self.air_surge_lacks_the_edge(g, pid, target, status.bombers) {
            return true;
        }
        if g.apply(pid, &action).is_err() || !declares {
            return true;
        }
        if let Some(active) = self.air_surge_plan.as_mut() {
            active.declared_turn = Some(g.turn);
            active.phase = AirSurgePhase::Exploit;
        }
        self.air_surge_census.declarations += 1;
        if let Some(city) = g.cities.get(&plan.objective_city) {
            think!(self.journal(), Military, Strategy,
                   "The air surge opens on {}", city.name;
                   "{} bombers in range and {} {}s ready, {} turns after the appointment{}",
                   status.bombers, status.bodies, plain(plan.body_unit.as_str()),
                   g.turn.saturating_sub(plan.appointed_turn),
                   if metal_grab { "; the ground package takes the wing's Aluminum" } else { "" });
        }
        true
    }

    /// An urgent ordinary declaration can precede the wing's readiness.
    /// Record that actual war so maintenance does not mistake it for an
    /// opponent interrupting the appointment on the next observed board.
    pub(crate) fn air_surge_join_declared_war(&mut self, g: &Game, pid: usize, target: usize) {
        if !self.surge_plays_domination(g) || !g.is_at_war(pid, target) {
            return;
        }
        let Some(plan) = self.air_surge_plan.as_mut().filter(|plan| {
            plan.target_player == target && plan.declared_turn.is_none() && !plan.opened_at_war
        }) else {
            return;
        };
        plan.declared_turn = Some(g.turn);
        plan.phase = AirSurgePhase::Exploit;
        self.air_surge_census.declarations += 1;
    }
}

#[cfg(test)]
mod production_queue_tests;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod research_milestone_tests;

#[cfg(test)]
mod war_retarget_tests;

#[cfg(test)]
mod team_tests;

#[cfg(test)]
mod wartime_research_tests;

#[cfg(test)]
mod urgent_denial_opening_tests;

#[cfg(test)]
mod field_slot_tests;

#[cfg(test)]
mod wing_grows_tests;

mod raids;

mod heretic_hunt;

mod denouncement;
mod readiness;

#[cfg(test)]
mod modernization_budget_tests;

#[cfg(test)]
mod front_hold_tests;

#[cfg(test)]
mod open_foothold_tests;

#[cfg(test)]
mod air_base_range_tests;

mod declaration_capture;
