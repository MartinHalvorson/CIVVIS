//! `settler-walk-deadline`: an opening Settler that has been out of a city
//! longer than the walk that wins stops chasing a ranked site and founds
//! the best legal one it can reach at once.
//!
//! ## What the latest live runs say (forensic of 2026-09-01)
//!
//! Every recorded win came from 4–6 cities at turn 60
//! (`advanced/expansion_schedule.rs`). The 08-31 King runs on this machine
//! and the 09-01 Emperor runs on the fleet (`tools/live_ledger.py`) were
//! read settler by settler — the turn each one appeared, the turn it founded
//! or was lost, every turn it stood still and why — with all eight host-only
//! expansion genes (`parallel-settlers`, `land-grab`, `host-settler-pop`,
//! `opening-settler-waits`, `fog-land-capacity`, `era-paced-expansion`,
//! `escort-patience-runs-out`, `live-move-refusal-break`) live and
//! `expansion-schedule` forced on. Settlers counted below are those built by
//! turn 60, the first Settler excluded; "walk" is built → founded.
//!
//! | corpus | runs | cities@60 | built | founded | lost | mean walk | turns per tile | walker-turns still |
//! |---|---:|---|---:|---:|---:|---:|---:|---:|
//! | King 08-31 (local) | 7 | 4, 2, 4, 4, 5, 4, 5 | 35 | 33 | 2 | 14.9 | 1.60 | 32% |
//! | Emperor 09-01 (fleet) | 9 | 2, 4, 3, 2, 3, 2, 7, 3, 4 | 41 | 27 | **13** | 12.7 | 2.83 | **48%** |
//!
//! **The pipeline is not the blocker any more.** Classifying every city-turn
//! up to turn 60 against the schedule's own pace: on pace (cities plus
//! walkers at or above it) 402 of 407 city-turns locally and 501 of 528 on
//! Emperor; behind with a Settler in production 4 and 11; behind because no
//! city had reached the population floor **0 and 0**; behind with a Settler
//! buildable and nothing building it 1 and 16 (one Emperor run). Counting
//! walkers as cities, every one of the sixteen runs stood at 4–7 by turn 60.
//! Counting cities, they stood at 2–5. On the live seat
//! `settler_in_flight_allowed` is answered by `expansion-schedule`, then
//! `land-grab` (two walkers plus one per three cities); `parallel-settlers`
//! never decides and `host-settler-pop` already lowers the floor to the
//! host's two — none of the host-only pipeline genes is the lever left.
//!
//! **The walkers do not convert.** The ten longest local walks (over 15
//! turns) took 311 of the 491 turns walked for 185 straight-line tiles; on
//! Emperor a walk covers a tile every 2.8 turns and a third of the Settlers
//! built by turn 60 were taken before founding. Where the still turns go,
//! on the corpus with a journal: the host's capture hold
//! (`settler_barbarian_combat_capture_hold`) 31% of them, the planner's own
//! "HELD short — the safe-step guard rejected every neighbour" and "holds …
//! every step is in a hostile's reach" 26%, a guard it waits for 6%, a
//! refused host move 5%, the rest unattributed. Run `civvis-20260831T085324Z`
//! is the shape of it: the second Settler left at t19 and founded at t62,
//! setting five different sites aside for "step risk above the limit" and
//! marching between them, 5–7 tiles from where it stood, for 43 turns while
//! the empire held two cities. Every pipeline rule counts that walker as a
//! city (`city_count + settlers`), so it also blocked its own replacement.
//!
//! ## What the gene does
//!
//! It puts a clock on the walk. A Settler whose walk began by the band turn
//! ([`AdvancedAi::expansion_band_turn`], turn 60 of the ladder's clock) and
//! that has spent [`SETTLER_WALK_DEADLINE_STANDARD`] standard turns out of a
//! city (twelve on Online speed — above the median live walk and under every
//! long one) sets the ordinary site search aside and takes the best legal
//! site within [`SETTLER_WALK_DEADLINE_RADIUS`] tiles of where it stands, the
//! tile underfoot included: founding at once if that is the best, else one
//! safe step and founding on arrival. A site within reach must beat the tile
//! underfoot by [`SETTLER_WALK_DEADLINE_STEP_MARGIN`] to be worth the extra
//! turn, and must be worth at least [`SETTLER_WALK_DEADLINE_VALUE_SHARE`] of
//! the site the Settler was walking to — a city near enough is taken over a
//! better one it has not reached in twelve turns, but not a wasteland over a
//! plan.
//!
//! Turns spent standing on an own city tile or embarked do not count: the
//! clock measures the walk, not a guard wait at home or a crossing to
//! another landmass (the first fires probe of this gene, without those two
//! exclusions and the value floor, packed cities beside the capital and cut
//! overseas colonies short — 0.56 fewer cities a seat, −18 wins per hundred).
//!
//! The choice keeps every legality and Loyalty guard the ordinary founding
//! keeps: the host's blocked plots, this Settler's dead sites, another
//! Settler's reservation, the capture scars, a rival's sphere on a Science
//! lane, the frontier or rate Loyalty verdict, and the engine's own revolt
//! forecast at the twenty-turn floor of the exhaustion search. The step is
//! the ordinary safe step, so it still refuses a tile a visible hostile can
//! take. It runs after the emergency flee and the retreat from a threatened
//! tile, before the target search, so a Settler in a raider's reach still
//! leaves first. It never touches the pipeline, the Settler's production
//! value, or `desired_cities`. Off, every path is byte-identical.
//!
//! ⚠ Native walks are shorter (mean 7.3, p90 16 in `settler_walk_census`),
//! so on the screen this fires on the tail — that is the fires probe under
//! `docs/gene_screens/fires/settler-walk-deadline.json`. The live claim is
//! the table above; the live measurement to read is cities@60 and the
//! settler fates on the next runs with the tag in `~/.civvis-live-force-on`.
//!
//! ## `settler-walk-clock-runs-all-game` (2026-11-27)
//!
//! Live Tournament 7 (Lv 8 Deity, Online): the reviewer named "no city for
//! 58 turns while settlers were held short" in 4 of 40 games. In those four,
//! 23 Settlers walked 10 turns or more, up to 112, and this gene fired in
//! none of them, nor did `stalled-settler-takes-a-safe-site`, though both
//! were armed. Across all 40 games the deadline fired in 3. Two gaps:
//!
//! - The clock ticked only on turns that reached the deadline check. The
//!   flee, the walk to shelter (`settler-shelters-from-the-war`) and the
//!   retreat from a threatened tile return before it, so their turns out of
//!   a city were never counted: up to 39 shelter-walk turns and 20 retreat
//!   turns a game in the four.
//! - The deadline ignored every walk begun after the band turn (t60 on
//!   Online). 19 of the 23 long walks began after it (104911Z: one walk from
//!   t80 to t192).
//!
//! With the gene on, the clock ticks at the top of every Settler step (the
//! same once-a-turn note, with the same home and embarked exclusions), and
//! the deadline applies to every walk. Off, every path is byte-identical.
//!
//! ## `overdue-settler-founds-what-it-reaches` (2026-12-06)
//!
//! Live T11 (Lv 8/6, Online), six of 40 reviewed games: "no city founded for
//! 55 turns while settlers were held short". All six ran with this gene, the
//! clock gene, `stalled-settler-takes-a-safe-site` and
//! `stalled-settler-keeps-its-safe-site` armed. Settlers still walked 30-87
//! turns (042818Z: t35-t116, t64-t120, t70-t143; 134125Z: t58 to its capture
//! at t134, t60-t147). The deadline fired in 1 game of the 6, at 30 and 53
//! turns out against 16: each turn past the deadline it asks for a legal
//! site within two tiles worth half the target, finds none (the Settler
//! stands three to ten tiles from any legal ground, beside its own cities
//! after a retreat), and hands the Settler back to the far search, which
//! re-targets it every turn or two ("sets ... aside (step risk above the
//! limit)", "changes its destination" 77 turns in 042818Z alone). At t102 of
//! 042818Z two overdue Settlers each named (61, 11), one tile from the
//! nearer, and the safe step refused that one tile for a raider's reach: the
//! site was set aside and the empire founded at t116 on a site worth -11.3.
//!
//! Half again past the deadline (24 Online turns out of a city) the overdue
//! Settler takes the best legal site within [`overdue::OVERDUE_SETTLER_RADIUS`]
//! tiles, every legality and Loyalty guard kept, no value floor, each tile
//! of distance charged the step margin, and HOLDS it for
//! [`overdue::OVERDUE_SETTLER_HOLD_STANDARD`] standard turns instead of re-picking.
//! It founds underfoot when it stands on it; it takes the last step onto an
//! adjacent site when it can pay the step and still found this turn, hostile
//! reach or not (a city is founded at once, so no civilian is left there to
//! capture); otherwise it takes the ordinary safe step, founds on a legal
//! tile underfoot when even that is refused, and else holds. The flee and
//! the threatened-tile retreat still run first. Off, every path is
//! byte-identical.
//!
//! ## `overdue-clock-counts-the-held-turns` (2026-12-07)
//!
//! Live T11 (Lv 8/7/6, Online), six more of 40 reviewed games named the same
//! gap after `overdue-settler-founds-what-it-reaches` was armed (062733Z,
//! 092320Z, 093543Z, 123907Z, 125521Z, 20261208T042502Z; it is in every
//! game's `genome_treatments.forced`). It fired in ONE of them. The reason is
//! its clock: it reads the walk clock's turns *out of a city on land*, and a
//! turn sheltering in one of our cities or waiting afloat is not one.
//!
//! - 123907Z: Settler 983047 left at t53 and the gene took its site at t93,
//!   "27 turns out of a city against 24": 40 game turns, 13 of them not
//!   counted. It founded at t99.
//! - 062733Z: Settler 1179659 walked t55-t115 (60 turns) and the gene never
//!   fired; `settler-shelters-from-the-war` kept it in Tervanna or Aduatuca
//!   on most turns t55-t64 while Mapuche soldiers stood 3-6 tiles off.
//! - 125521Z (an island start): Settlers 2883596 (t95-t121), 3211283
//!   (t102-t129) and 3604488 (t109-t137) each spent 25-28 game turns out, with
//!   turns "holds for a naval escort" afloat, and none read 24.
//! - 20261208T042502Z: Settler 2359296 walked t88-t113, sheltering and called
//!   back for its guard, and founded at t114 without the gene firing.
//!
//! The gene runs the same overdue step (it needs
//! `overdue-settler-founds-what-it-reaches` neither on nor off) on a clock of
//! every game turn since the walk began, never less than the turns out. The
//! step itself is unchanged: it still runs after the flee, the threatened-
//! tile retreat and the war shelter, and still waits while the Settler is
//! afloat, so it never walks a sheltering Settler into an enemy soldier's
//! reach; it takes the nearest legal ground once the shelter or the crossing
//! ends instead of resuming a ten-tile march. Off, every path is
//! byte-identical.

use super::settler_never_idles::STRANDED_SITE_MIN_HOLD_TURNS;
use super::{AdvancedAi, SiteForecast, VictoryTarget};
use crate::game::{Action, Game};
use crate::think;
use crate::Pos;

pub(in crate::ai::advanced) mod overdue;

/// Standard turns a Settler may spend out of a city before the deadline:
/// twelve on Online speed. The live walks that founded averaged 12.7–14.9
/// turns with the long tail (over 15) taking 63% of all turns walked; the
/// median walk is well under this and the walks that cost the band are all
/// over it.
pub const SETTLER_WALK_DEADLINE_STANDARD: u32 = 24;

/// How far the deadline looks: two tiles, one turn of a Settler's walk on
/// open ground. A site farther than that is the walk the deadline ends.
pub const SETTLER_WALK_DEADLINE_RADIUS: i32 = 2;

/// A site within reach must be worth this much more than the tile the
/// Settler stands on to be worth another turn out of a city.
pub const SETTLER_WALK_DEADLINE_STEP_MARGIN: f64 = 3.0;

/// The least a site within reach may be worth, as a share of the site the
/// Settler was walking to. Half: the deadline trades a better city for a
/// nearer one, never a plan for a wasteland. The site it was walking to is
/// read as the walk standard, the best one it has been sent to that can
/// still take a city: see `advanced/settler_walk_standard.rs`.
pub const SETTLER_WALK_DEADLINE_VALUE_SHARE: f64 = 0.5;

impl AdvancedAi {
    /// The deadline in this game's turns.
    pub(super) fn settler_walk_deadline_turns(g: &Game) -> u32 {
        g.standard_duration(SETTLER_WALK_DEADLINE_STANDARD).max(1)
    }

    /// Advance this Settler's walk clock, once per turn, and return
    /// `(turn the walk began, turns out of a city)`. A turn on an own city
    /// tile or embarked is not a turn out. Entries follow the unit
    /// (`remap_unit_memory`) and die with it.
    pub(super) fn note_settler_walk(&mut self, g: &Game, pid: usize, uid: u32) -> (u32, u32) {
        let unit = &g.units[&uid];
        let at_home = g
            .city_at(unit.pos)
            .is_some_and(|cid| g.cities[&cid].owner == pid);
        let out = !at_home && !g.is_embarked(unit);
        let turn = g.turn;
        self.settler_walk_clock
            .retain(|other, _| g.units.contains_key(other));
        let entry = self
            .settler_walk_clock
            .entry(uid)
            .or_insert((turn, turn, 0));
        if entry.1 != turn {
            entry.1 = turn;
            if out {
                entry.2 += 1;
            }
        }
        (entry.0, entry.2)
    }

    /// Turns this Settler has spent out of a city, as last noted.
    #[cfg(test)]
    pub(super) fn settler_turns_out(&self, uid: u32) -> u32 {
        self.settler_walk_clock
            .get(&uid)
            .map_or(0, |(_, _, out)| *out)
    }

    /// Every legal site within the deadline radius and what it is worth,
    /// the tile underfoot included and every other tile charged the step
    /// margin. Empty when nothing within reach may be founded.
    pub(super) fn settler_walk_deadline_candidates(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Vec<(Pos, f64)> {
        let here = g.units[&uid].pos;
        self.settler_legal_sites_within(g, pid, uid, SETTLER_WALK_DEADLINE_RADIUS)
            .into_iter()
            .map(|pos| {
                let margin = if pos == here {
                    0.0
                } else {
                    SETTLER_WALK_DEADLINE_STEP_MARGIN
                };
                (pos, self.settle_value(g, pid, pos) - margin)
            })
            .collect()
    }

    /// Every tile within `radius` of this Settler that it may found on now
    /// or after a walk, under every legality and Loyalty guard the ordinary
    /// founding keeps: the host's blocked plots, this Settler's dead sites
    /// and avoided site, the capture scars, another Settler's reservation, a
    /// route (the tile underfoot needs none), a priceable site, a rival's
    /// sphere on a Science lane, the frontier or rate Loyalty verdict, and
    /// the engine's own revolt forecast at the twenty-turn floor of the
    /// exhaustion search. Shared by `settler-walk-deadline` and
    /// `stalled-settler-takes-a-safe-site`.
    pub(super) fn settler_legal_sites_within(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        radius: i32,
    ) -> Vec<Pos> {
        let here = g.units[&uid].pos;
        self.settler_legal_among(g, pid, uid, g.wdisk(here, radius))
    }

    /// The tiles of `candidates` this Settler may found on now or after a
    /// walk, under the guards [`Self::settler_legal_sites_within`] lists.
    /// `stalled-settler-keeps-its-safe-site` asks it of one held site.
    pub(super) fn settler_legal_among(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        candidates: Vec<Pos>,
    ) -> Vec<Pos> {
        let here = g.units[&uid].pos;
        let avoid = self.settler_avoid.get(&uid).map(|(pos, _)| *pos);
        let science_targeted = self.active_victory_target(g) == Some(VictoryTarget::Science);
        let loyalty_rate = self.base.loyalty_rate_alarm || science_targeted;
        candidates
            .into_iter()
            .filter(|pos| {
                // One Loyalty forecast for this site, shared by the verdict
                // and the hold below. See `AdvancedAi::site_forecast_revolt`.
                let forecast = SiteForecast::new();
                self.base.valid_settle_site(g, pid, *pos)
                    && !g.blocked_city_sites.contains(pos)
                    && !self.settler_site_is_dead(uid, *pos)
                    && Some(*pos) != avoid
                    && !self.settler_capture_scars.contains_key(pos)
                    && !self.settler_target_reserved_by_other(g, pid, uid, *pos)
                    && (*pos == here || g.route_step(uid, *pos, 0).is_some())
                    && self.exhaustion_site_unpriceable(g, pid, *pos).is_none()
                    && !(science_targeted && Self::inside_rival_sphere(g, pid, *pos))
                    && if loyalty_rate {
                        self.settle_site_loyalty_verdict_with(g, pid, *pos, &forecast)
                            .is_none()
                    } else {
                        self.settle_site_frontier_loyalty_verdict_with(g, pid, *pos, &forecast)
                            .is_none()
                    }
                    // `pressed-site-sends-the-governor`: less a revolt the
                    // Governor we can send would stop; the forecast itself
                    // with the gene off.
                    && self
                        .unheld_site_revolt(g, pid, *pos, &forecast)
                        .filter(|(_, turns)| {
                            science_targeted || *turns < STRANDED_SITE_MIN_HOLD_TURNS
                        })
                        .is_none()
            })
            .collect()
    }

    /// Finish an accepted nearby founding on its last step. Otherwise take
    /// the best of [`Self::settler_walk_deadline_candidates`] that clears
    /// the value floor, skipping the tile underfoot when the engine will
    /// not take a city there.
    pub(super) fn settler_walk_deadline_site(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
    ) -> Option<(Pos, f64)> {
        let here = g.units[&uid].pos;
        // Half the walk standard, never less than half the plan it holds.
        // See `advanced/settler_walk_standard.rs`.
        let floor = self.settler_walk_floor(g, pid, uid);
        // The two-tile search moves with the Settler. Re-ranking on every
        // step can trade the selected city for a new horizon indefinitely.
        // Keep only a plan already accepted for a quick founding, still in
        // reach and passing all of the same checks on the current board.
        let approach = self.settler_targets.get(&uid).copied().filter(|site| {
            self.settler_relaxed_targets.get(&uid) == Some(site) && g.wdist(here, *site) <= 1
        });
        self.settler_walk_deadline_candidates(g, pid, uid)
            .into_iter()
            .filter(|(pos, worth)| {
                (*pos != here || g.can_found_city(uid)) && floor.is_none_or(|floor| *worth >= floor)
            })
            .max_by(|a, b| {
                (Some(a.0) == approach)
                    .cmp(&(Some(b.0) == approach))
                    .then_with(|| a.1.total_cmp(&b.1))
                    .then_with(|| b.0.cmp(&a.0))
            })
    }

    /// The deadline's turn, when it has come: `Some(acted)` when the Settler
    /// founded or stepped toward the site within reach, `None` when the walk
    /// began after the band turn, is still inside its deadline, or nothing
    /// within reach may be founded — the ordinary step then runs untouched.
    pub(super) fn settler_walk_deadline_step(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.settler_walk_deadline {
            return None;
        }
        let (began, out) = self.note_settler_walk(g, pid, uid);
        let deadline = Self::settler_walk_deadline_turns(g);
        // `settler-walk-clock-runs-all-game` holds every walk to the
        // deadline, however late it began.
        let opening = began <= Self::expansion_band_turn(g);
        if !(opening || self.settler_walk_clock_runs_all_game) || out < deadline {
            return None;
        }
        let here = g.units[&uid].pos;
        if g.is_embarked(&g.units[&uid]) {
            return None;
        }
        let (site, worth) = self.settler_walk_deadline_site(g, pid, uid)?;
        if site == here {
            return Some(self.found_at_walk_deadline(g, pid, uid, out, deadline, worth));
        }
        think!(self.journal(), Expansion, Detail,
               "Settler past its walk deadline takes {site:?}";
               "{out} turns out of a city against a deadline of {deadline}; the chosen legal \
                site within {SETTLER_WALK_DEADLINE_RADIUS} tiles is worth {worth:.1} net of \
                the step, and a city there beats the site it has not reached"; site);
        self.settler_targets.insert(uid, site);
        self.settler_relaxed_targets.insert(uid, site);
        self.settler_stalls.remove(&uid);
        self.settler_closest.remove(&uid);
        if self.settler_step_toward_safe(g, pid, uid, site) {
            return Some(true);
        }
        // The safe step refused every neighbour. Standing here is what the
        // corpus measured as the loss; a city here cannot be captured by the
        // raiders holding it, so found underfoot when that is legal too.
        let here_worth = self
            .settler_walk_deadline_candidates(g, pid, uid)
            .into_iter()
            .find(|(pos, _)| *pos == here)
            .map(|(_, worth)| worth);
        match here_worth {
            Some(worth) if g.can_found_city(uid) => {
                Some(self.found_at_walk_deadline(g, pid, uid, out, deadline, worth))
            }
            _ => None,
        }
    }

    /// Found underfoot at the deadline. A Decision line asserts an applied
    /// action, never an intention, so it is journaled after the engine
    /// answers; the site is priced before, for the reason on the ordinary
    /// founding branch.
    fn found_at_walk_deadline(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        out: u32,
        deadline: u32,
        worth: f64,
    ) -> bool {
        let here = g.units[&uid].pos;
        if !g.can_found_city(uid) {
            return false;
        }
        self.settler_targets.remove(&uid);
        self.settler_relaxed_targets.remove(&uid);
        self.settler_stalls.remove(&uid);
        self.settler_blocked_turns.remove(&uid);
        self.settler_closest.remove(&uid);
        let founded = g.apply(pid, &Action::FoundCity { unit: uid }).is_ok();
        if founded {
            think!(self.journal(), Expansion, Decision,
                   "Founding a city at {here:?} at the walk deadline";
                   "{out} turns out of a city against a deadline of {deadline}; the site is \
                    worth {worth:.1}, and every turn a Settler walks is a city it is not"; here);
        } else {
            think!(self.journal(), Expansion, Detail,
                   "Founding refused at {here:?} at the walk deadline";
                   "the engine would not take the city; the settler will re-plan"; here);
        }
        founded
    }
}
