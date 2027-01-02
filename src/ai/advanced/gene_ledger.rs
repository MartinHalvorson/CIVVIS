//! The gene ledger: what the screen has measured about every gene, and the
//! deployment genome the batch rule — under the operator's pins — decides
//! from it.
//!
//! ⚠ Names in this module doc are code spans, not intra-doc links, and have to
//! stay that way: `ai::advanced` is a private module, so `cargo doc` documents
//! neither it nor this module, and a link from a `//!` doc inside it cannot
//! resolve — not as a bare name, not as `self::`. Items *within* the module,
//! whose docs hang off `AdvancedAi`, link normally.
//!
//! ⭐ ONE SCREEN. Operator directive 2026-08-22: every row here comes from the
//! same shape — six majors on 74x46 continents with nine city-states, Online
//! speed to its own 250-turn clock, all six victory lanes, every seat carrying
//! its own drawn genome against the best-genome baseline. There is no second
//! regime to reconcile, and `tools/genes.py` refuses a source played at
//! any other profile. The columns carried over from the pre-2026-08-22 Pangaea
//! screens are marked `legacy` in `docs/gene_ledger.json`: history retained
//! as evidence beside the batch rule's answer.
//!
//! ★★★★ THE CURRENT DEPLOYMENT SELECTION (operator, 2026-09-02; hysteresis
//! 2026-09-09). A screenable gene's reading is the completed-player-seat-
//! weighted average of its unrounded on-versus-baseline `win_delta_pp`
//! readings from its latest three reporting batches, in wins per 10,000
//! player seats; a gene with fewer than three readings uses every available
//! one. A gene that was off in the previous published selection turns on only
//! when that average is strictly greater than +3; a gene that was on stays on
//! unless it is strictly below −3, so one batch's bounce cannot flip a
//! default (#3236 flipped 32 defaults off from a single batch; the ledger's
//! `rules.hysteresis_held` names the genes kept on by the band, and
//! `rules.prior_deployment_genome` the selection it read). Every other
//! screenable gene is off. The chosen tags are written as
//! `DEPLOYMENT_GENOME`, one version per family.
//!
//! The three displayed batch columns and the historical `batch_rule` remain
//! recorded as evidence. The selected genome uses
//! `operator-retained-selection`, so later report-only table rotations refresh
//! that evidence without silently changing live behavior. There are no manual
//! on or off overrides in this selection.
//!
//! ⭐ WITHIN A FAMILY (operator, 2026-08-23, restated 2026-08-25): every
//! version (`<base>-<n>`) is judged by the rule on its own row, and a family
//! with a version on ships ONE version — its head, the priced version with
//! the highest tracked wins (the ledger's pooled on−off *Diff*, ties to the
//! higher version), when the rule turns the head on, else the best version
//! by tracked wins among those the rule turns on.
//! `tools/genes.py::resolve_family_heads` writes that version into
//! `DEPLOYMENT_GENOME` and records each family's rule-on versions, head and
//! shipped version in `docs/gene_ledger.json` (`rules.family_heads`). A
//! family holds at most three versions; the third-best leaves before a
//! fourth is added (`python3 tools/genes.py versions`).
//!
//! ★★★★ AND IT IS PUBLISHED BESIDE A PRECISION-WEIGHTED POSTERIOR.
//! A threshold in column units is not a threshold in evidence: the screens
//! those columns come from resolve between ±29 and ±101 at 80% power, so the
//! same reading decides differently depending only on which screen priced the
//! gene. `posterior_pp` / `posterior_se_pp` are a random-effects
//! (DerSimonian–Laird) inverse-variance pool of every screen's on−off
//! difference on the win column's scale, with the between-screen
//! disagreement carried in the interval. They are observational evidence,
//! not a deployment rule; `GENE_HEURISTIC_RANKING.md` prints them beside
//! the rule's answer.
//!
//! Verdicts still say what screens proved; the latest three direct
//! on-versus-baseline readings and their exact completed-seat-weighted average
//! decide this explicit selection.
//!
//! The verdict block at the end of `genes.rs` is **generated** by
//! `tools/genes.py` from `gene_screen --analyze --json` outputs and
//! mirrored in `docs/gene_ledger.json`; a test holds the generated file and
//! the JSON together, and another re-derives every `default_on` from the
//! generated batch columns. The verdict rules live in the tool and are
//! repeated here so the reader of either side finds them:
//!
//! - `helps`: win z ≥ 2 with share z > −2, or share
//!   z ≥ 2 with win z > −2 (the screen's own `*` flag; `**` past the
//!   family-wise bar is recorded as strength, not required — with sixty-odd
//!   genes the family-wise bar would leave three on).
//! - `hurts`: the mirror image.
//! - `unresolved`: everything else, including a gene whose two axes
//!   disagree past |z| ≥ 2 and a gene the screens have not measured.
//!
//! The verdict is read off the newest screen that priced the gene; it is
//! evidence only and does not reach the default.
//!
//! `apply_gene_ledger` is what `enable_live_bridge` and
//! `enable_engine_repairs` end with: every live treatment and production
//! treatment the ledger does not default on is withheld, every opt-in it
//! defaults on is enabled. A screenable gene without a measurement row still
//! follows the rule (off until a batch prices it); a Firaxis-only flag, which the screen cannot
//! price, is left exactly as the bundle set it. The `_universe` twins of those
//! two helpers set every flag and skip the ledger: they are the genome's
//! universe, for
//! `gene_screen` (which sets each gene to its drawn state explicitly) and for
//! the membership tests.

use super::AdvancedAi;
use crate::fast_map::{FastMap, FastSet};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Helps,
    Hurts,
    Unresolved,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Helps => "helps",
            Verdict::Hurts => "hurts",
            Verdict::Unresolved => "unresolved",
        }
    }
}

/// The screen's measurement of one gene, as it printed it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    /// Complete pairs (seat pairs in an all-seats file) the estimate rests on.
    pub pairs: usize,
    pub win_delta_pp: f64,
    pub win_z: f64,
    pub share_delta_pp: f64,
    pub share_z: f64,
    /// The rows file the number was read from.
    pub source: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeneVerdict {
    pub tag: &'static str,
    pub verdict: Verdict,
    /// Whether the batch rule turns the gene on — whether it is in
    /// `DEPLOYMENT_GENOME`, which `the_default_follows_the_batch_rule`
    /// re-derives from `BATCH_COLUMNS`.
    pub default_on: bool,
    /// ± wins per 10,000 on-arm seats at the gene's measured on-rate in the latest
    /// screen that priced it: `GENE_HEURISTIC_RANKING.md`'s
    /// *± Wins / 10k seats*. `None` when no screen has priced it.
    pub wins_last_10k: Option<i32>,
    /// The same figure from the screen before that — *± Wins / 10k seats prior*.
    /// `None` when the gene has only one reading.
    ///
    /// The JSON and `GENE_HEURISTIC_RANKING.md` also carry `wins_third_10k`,
    /// the screen before this one, so a reader can assess trends. These are
    /// the SOURCES' on-arm columns and are evidence only; the default reads
    /// the reporting batches' total-seat columns in `BATCH_COLUMNS`.
    pub wins_prior_10k: Option<i32>,
    /// `GENE_HEURISTIC_RANKING.md`'s *Diff*: the pooled on win rate minus the
    /// pooled off win rate in percentage points, over **every** screen that
    /// priced the gene, each weighted by its on-arm seats. It is evidence only.
    /// `None` when no screen has priced it.
    pub win_diff_pp: Option<f64>,
    /// The precision-weighted pooled effect, in wins per 10,000 on-arm seats:
    /// a random-effects (DerSimonian–Laird) inverse-variance pool of every
    /// screen's on−off difference on the win column's scale, with the
    /// between-screen disagreement carried in the error rather than assumed
    /// away. `None` when no screen has priced the gene.
    pub posterior_pp: Option<f64>,
    /// That pooled effect's standard error, same units. A 95% interval is
    /// `posterior_pp ± 1.96 × posterior_se_pp`.
    pub posterior_se_pp: Option<f64>,
    /// Past the family-wise bar of the screen that supplied the verdict.
    pub family_wise: bool,
    /// The newest screen's paired contrast for this gene.
    pub screen: Option<Measure>,
}

/// The generated policy, deployment genome, batch columns and measurement
/// rows at the end of `genes.rs`, written by `python3 tools/genes.py write`.
mod table {
    pub(super) use super::super::genes::{
        BATCH_COLUMNS, DEPLOYMENT_GENOME, DEPLOYMENT_POLICY, OPERATOR_DEFAULT_OFF,
        OPERATOR_DEFAULT_ON, VERDICTS as ROWS,
    };
}

/// The batch rule reads at most this many batches: the ranking's three
/// columns, newest first.
pub const BATCH_RULE_WINDOW: usize = 3;
/// A gene whose batches are not all positive ships only when their mean
/// exceeds this many wins per 10,000 total seats.
pub const BATCH_RULE_AVERAGE: f64 = 7.0;
/// A gene reading below this in every one of three batches leaves the pool.
pub const BATCH_RULE_REMOVE_BELOW: i32 = -10;

/// What the batch rule says about one gene.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchRule {
    /// The gene defaults on.
    On,
    /// The gene defaults off.
    Off,
    /// The gene leaves the gene pool: its code is cut.
    Remove,
}

/// ⭐ THE BATCH RULE — the operator's words (2026-08-25) as a function, the
/// twin of `tools/genes.py::batch_rule`. `columns` are one gene's batch
/// readings newest first: wins ± per 10,000 total seats in the ranking's
/// *Last*, *Prior* and *Third Batch* columns, `None` where that batch did
/// not price the gene. Read over the batches that priced the gene:
///
/// 1. three batches all below [`BATCH_RULE_REMOVE_BELOW`] → `Remove`;
/// 2. two or three batches negative → `Off`;
/// 3. three batches all positive → `On`;
/// 4. three batches, exactly two positive, mean > [`BATCH_RULE_AVERAGE`] → `On`;
/// 5. one or two batches, exactly one positive, mean > 7 → `On`;
/// 6. two batches, both positive → `On`;
/// 7. otherwise `Off` — no batch, or a zero, is neither positive nor negative.
pub fn batch_rule(columns: &[Option<i32>; BATCH_RULE_WINDOW]) -> BatchRule {
    let read: Vec<i32> = columns.iter().flatten().copied().collect();
    if read.is_empty() {
        return BatchRule::Off;
    }
    let positive = read.iter().filter(|&&column| column > 0).count();
    let negative = read.iter().filter(|&&column| column < 0).count();
    let mean = read.iter().sum::<i32>() as f64 / read.len() as f64;
    if read.len() == BATCH_RULE_WINDOW
        && read.iter().all(|&column| column < BATCH_RULE_REMOVE_BELOW)
    {
        return BatchRule::Remove;
    }
    if negative >= 2 {
        return BatchRule::Off;
    }
    if read.len() == BATCH_RULE_WINDOW {
        if positive == BATCH_RULE_WINDOW || (positive == 2 && mean > BATCH_RULE_AVERAGE) {
            return BatchRule::On;
        }
        return BatchRule::Off;
    }
    if (read.len() == 2 && positive == 2) || (positive == 1 && mean > BATCH_RULE_AVERAGE) {
        return BatchRule::On;
    }
    BatchRule::Off
}

/// The three batch columns the rule read for a tag, `None` when no reporting
/// batch has priced it (which the rule reads as off).
pub fn batch_columns(tag: &str) -> Option<&'static [Option<i32>; BATCH_RULE_WINDOW]> {
    table::BATCH_COLUMNS
        .iter()
        .find(|(name, _)| *name == tag)
        .map(|(_, columns)| columns)
}

/// Every gene the ledger has a verdict for, in the generated order.
pub fn gene_ledger() -> &'static [GeneVerdict] {
    table::ROWS
}

/// The explicit deployment policy recorded with this generated set.
pub fn deployment_policy() -> &'static str {
    table::DEPLOYMENT_POLICY
}

/// Whether a tag is in the explicit deployment genome: its available latest
/// three on-versus-baseline readings have a completed-seat-weighted average
/// strictly above +3 wins per 10,000 player seats, or it was already on and
/// that average is not strictly below −3 (the hysteresis band).
pub fn deployment_default_on(tag: &str) -> bool {
    // Asked of every gene each time an agent is seated; see `genes::gene`.
    static ON: OnceLock<FastSet<&'static str>> = OnceLock::new();
    ON.get_or_init(|| table::DEPLOYMENT_GENOME.iter().copied().collect())
        .contains(tag)
}

/// ⭐ The genes the operator named on by hand, in generated order. Each ships
/// on whatever [`batch_rule`] reads from its [`batch_columns`].
pub fn operator_pins() -> &'static [&'static str] {
    table::OPERATOR_DEFAULT_ON
}

/// Whether the operator pinned this tag on above the batch rule.
pub fn operator_pinned_on(tag: &str) -> bool {
    table::OPERATOR_DEFAULT_ON.contains(&tag)
}

/// ⭐ The genes the operator named OFF by hand, in generated order — the
/// mirror of [`operator_pins`]. Each ships off whatever [`batch_rule`] reads
/// from its [`batch_columns`].
pub fn operator_holds() -> &'static [&'static str] {
    table::OPERATOR_DEFAULT_OFF
}

/// Whether the operator held this tag off above the batch rule.
pub fn operator_pinned_off(tag: &str) -> bool {
    table::OPERATOR_DEFAULT_OFF.contains(&tag)
}

/// The ledger's row for a published tag, if the screens have measured it.
pub fn ledger_verdict(tag: &str) -> Option<&'static GeneVerdict> {
    table::ROWS.iter().find(|row| row.tag == tag)
}

/// Tracked win-rate delta in percentage points on the current reporting
/// window: the mean of any non-`None` [`batch_columns`] readings (converted
/// from wins per 10,000 total seats by `/ 100.0`), falling back to
/// [`ledger_verdict`]'s `win_diff_pp` when no reporting batch has priced the
/// tag.
pub fn tracked_wins_pp(tag: &str) -> Option<f64> {
    if let Some(columns) = batch_columns(tag) {
        let (sum, count) = columns
            .iter()
            .flatten()
            .fold((0_i64, 0_usize), |(s, n), &col| (s + i64::from(col), n + 1));
        if count > 0 {
            return Some(sum as f64 / (count as f64 * 100.0));
        }
    }
    ledger_verdict(tag).and_then(|row| row.win_diff_pp)
}

/// Whether the screen can price a tag at all: the engine repairs, the
/// production genes and the opt-ins — `gene_screen`'s own universe. A
/// host-only flag is not here, and the ledger has nothing to say about it.
pub fn screenable(tag: &str) -> bool {
    super::gene(tag).is_some_and(|gene| gene.screenable())
}

/// Whether a gene is on in the explicit deployment genome. A screenable tag
/// outside that selection is off. `None` for
/// a gene the screen cannot price (the Firaxis-only flags), which the bundle
/// leaves as it set it.
pub fn ledger_default_on(tag: &str) -> Option<bool> {
    default_on(super::gene(tag)?)
}

/// [`ledger_default_on`] of a gene in hand.
fn default_on(gene: &super::Gene) -> Option<bool> {
    // A host-only flag is never governed by a screen row; the bundle retains
    // control of its live defaults.
    (gene.screenable()).then(|| deployment_default_on(gene.tag))
}

/// Whether a live treatment is normally present in the universe but held out
/// of deployment by the ledger. These are the only live genes an explicit
/// verification arm may force on: host-only rows already ship as the universe
/// set them, while production opt-ins are not part of that universe at all.
pub fn ledger_held_live_treatment(tag: &str) -> bool {
    super::gene(tag).is_some_and(held_live)
}

fn held_live(gene: &super::Gene) -> bool {
    gene.live() && default_on(gene) == Some(false)
}

/// Every live treatment an explicit ledger-override arm may restore, in
/// registry order. This is deliberately narrower than every default-off gene:
/// the caller begins from the live universe, so only its withheld rows can be
/// restored without silently enabling a different bundle.
/// A production opt-in the ledger does not turn on. `--with` may seat one,
/// so a gene priced on the arena can be tried on the live board before the
/// whole-game screen has had its say — the arena is the gate for a tactical
/// gene and the screen is the no-harm check, and until the screen answers
/// there is otherwise no route to the live seat at all except a throwaway
/// build with the constructor flipped.
///
/// It is an *addition*, not the restoration `ledger_held_live_treatment`
/// describes: an opt-in was never in the live universe, so forcing one puts
/// a behaviour on the board that no default would.
pub fn ledger_held_opt_in(tag: &str) -> bool {
    super::gene(tag).is_some_and(held_opt_in)
}

fn held_opt_in(gene: &super::Gene) -> bool {
    gene.opt_in() && default_on(gene) != Some(true)
}

/// Every opt-in a live `--with` arm may seat, in registry order.
pub fn ledger_held_opt_ins() -> Vec<&'static str> {
    super::GENES
        .iter()
        .filter(|gene| gene.opt_in())
        .map(|gene| gene.tag)
        .filter(|tag| ledger_held_opt_in(tag))
        .collect()
}

/// Every tag a live `--with` arm may name: a held-off live treatment to
/// restore, or a held-off opt-in to add.
pub fn forceable_treatments() -> Vec<&'static str> {
    let mut tags = ledger_held_live_treatments();
    tags.extend(ledger_held_opt_ins());
    tags
}

/// Runtime families whose enable functions leave one member active at a time.
/// Most are formal ledger families, but `siege-is-progress` is deliberately
/// kept here as an orphaned v2/v3 pair: its retired v1 no longer participates
/// in the screen's family accounting while the two live flags remain
/// mutually exclusive. A new numbered member of one of these families is
/// covered automatically by its base name.
const MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES: &[&str] = &[
    "pingala-follows-research",
    "recovery-reads-the-war",
    "conversion-majority-alarm",
    "city-campaign",
    "coalition-before-war",
    "siege-is-progress",
    "never-an-empty-queue",
    "first-builder-reserve",
    "settler-backlog-brake",
    "treasury-at-work-2",
    "builder-workforce-recovery",
    "culture-building-catchup",
    "research-building-catchup",
    "age-closer",
    "builder-before-the-army",
    "campus-before-the-army",
    "colonization-earns-its-slot",
    "connect-the-luxury",
    "culture-keeps-every-border-open",
    "doomed-blow-veto",
    "first-granary-reserve",
    "industry-before-the-army",
    "opportunistic-war",
    "pass-picket",
    "policy-deck-hysteresis",
    "threatened-city-reserve",
    "trade-building-before-bankruptcy",
    "settler-shelters-from-the-war",
    "no-city-limit",
];

/// The family of versions a tag belongs to, when its versions clear one
/// another as they are switched on. `strategies::genes_on` reads it too.
pub fn mutually_exclusive_family(tag: &str) -> Option<&'static str> {
    // A published base can itself end in a number (`treasury-at-work-2`).
    // Recognize that exact base before looking for a numbered successor.
    if let Some(base) = MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES
        .iter()
        .copied()
        .find(|base| *base == tag)
    {
        return Some(base);
    }
    let candidate = match tag.rsplit_once('-') {
        Some((base, version)) if version.parse::<u32>().is_ok_and(|n| n >= 2) => base,
        _ => tag,
    };
    MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES
        .iter()
        .copied()
        .find(|family| *family == candidate)
}

/// Some generations clear predecessors only in one direction. In particular,
/// enabling bankruptcy v2 clears v1, but explicitly restoring v1 leaves both
/// on. Neither a last-version rule nor grouping every numbered tag as a
/// family describes those flags. Independent versions clear nothing here.
pub(crate) fn cleared_treatments(tag: &str) -> &'static [&'static str] {
    match tag {
        "amenity-project-preemption-2" => &["amenity-project-preemption"],
        "bankruptcy-exits-the-drain-2" => &["bankruptcy-exits-the-drain"],
        "battle-planner-2" => &["battle-planner"],
        "battle-planner-3" => &["battle-planner", "battle-planner-2"],
        "campus-adjacency-threshold-2" => &["campus-adjacency-threshold"],
        "coastal-city-sites-2" => &["coastal-city-sites"],
        "denial-spies-fill-every-slot-2" => &["denial-spies-fill-every-slot"],
        "denial-spies-fill-every-slot-3" => &[
            "denial-spies-fill-every-slot",
            "denial-spies-fill-every-slot-2",
        ],
        "government-ladder-2" => &["government-ladder-3"],
        "government-ladder-3" => &["government-ladder-2"],
        "guns-stay-out-of-reach-3" => &["guns-stay-out-of-reach"],
        "military-alliance-shield-2" => &["military-alliance-shield"],
        "naval-recon-2" => &["naval-recon"],
        "naval-recon-3" => &["naval-recon", "naval-recon-2"],
        "power-the-laboratory-2" => &["power-the-laboratory"],
        "science-victory-drive-2" => &["science-victory-drive"],
        "settler-shelters-from-the-war-3" => &["settler-shelters-from-the-war-2"],
        _ => &[],
    }
}

/// Resolve the tags a genome reported, including a header from before it
/// accounted for sibling switches. The header carries the held restores in
/// caller order. Never consult today's ledger about a recorded restore, or
/// resurrect a tag missing from the recorded treatments (e.g. --without).
pub fn active_treatment_versions<'a>(mut tags: Vec<&'a str>, restored: &[&str]) -> Vec<&'a str> {
    let requested: FastSet<_> = tags.iter().copied().collect();
    let mut winners = FastMap::default();
    let mut inactive = FastSet::default();
    for tag in tags.iter().chain(restored).copied() {
        if !requested.contains(tag) {
            continue;
        }
        if let Some(family) = mutually_exclusive_family(tag) {
            if let Some(old) = winners.insert(family, tag) {
                inactive.insert(old);
            }
        }
        inactive.extend(cleared_treatments(tag).iter().copied());
        inactive.remove(tag);
    }
    tags.retain(|tag| !inactive.contains(tag));
    tags
}

/// For a new live arm only the held names are restores. A name already
/// deployed has no effect on the order in which the live seat enables rows.
fn collapse_mutually_exclusive_treatments(
    tags: Vec<&'static str>,
    forced_on: &[&str],
) -> Vec<&'static str> {
    let restored: Vec<_> = forced_on
        .iter()
        .copied()
        .filter(|tag| ledger_held_live_treatment(tag) || ledger_held_opt_in(tag))
        .collect();
    active_treatment_versions(tags, &restored)
}

pub fn ledger_held_live_treatments() -> Vec<&'static str> {
    super::GENES
        .iter()
        .filter(|gene| gene.live())
        .map(|gene| gene.tag)
        .filter(|tag| ledger_held_live_treatment(tag))
        .collect()
}

/// The force list is queried once per gene. A scan wins for small arms,
/// but the live bundle has hundreds of names. Index membership only. The
/// actual restores still walk the caller's slice in its original order.
fn requested_treatment<'a>(forced_on: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
    let index = (forced_on.len() >= 16).then(|| forced_on.iter().copied().collect::<FastSet<_>>());
    move |tag| match &index {
        Some(tags) => tags.contains(tag),
        None => forced_on.contains(&tag),
    }
}

/// The two parts of the live seat's genome. Production rows are already
/// present in `AdvancedAi::new` and are not live treatments. Include them
/// while resolving versions (an opt-in can clear a production row), then
/// keep their separate identity in the genome event.
pub fn deployment_genes_with_forced_live(
    forced_on: &[&str],
) -> (Vec<&'static str>, Vec<&'static str>) {
    let requested = requested_treatment(forced_on);
    let genes = super::GENES;
    let tags = genes
        .iter()
        .filter(|gene| gene.production())
        .chain(genes.iter().filter(|gene| gene.live()))
        .chain(genes.iter().filter(|gene| gene.opt_in()))
        .filter(|gene| {
            ledger_default_on(gene.tag) != Some(false)
                || (!gene.production() && requested(gene.tag))
        })
        .map(|gene| gene.tag)
        .collect();
    collapse_mutually_exclusive_treatments(tags, forced_on)
        .into_iter()
        .partition(|tag| !super::gene(tag).is_some_and(|gene| gene.production()))
}

/// The live treatments and enabled opt-ins, excluding stock production rows.
pub fn deployment_treatments_with_forced_live(forced_on: &[&str]) -> Vec<&'static str> {
    deployment_genes_with_forced_live(forced_on).0
}

/// The unmodified deployment genome. Kept as a wrapper so every ordinary
/// controller continues to take the exact existing path.
pub fn deployment_treatments() -> Vec<&'static str> {
    deployment_treatments_with_forced_live(&[])
}

/// What `apply_gene_ledger` did, for the decide note and the tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GeneLedgerApplied {
    /// Live or production treatments the bundle had on and the ledger holds off.
    pub withheld: Vec<&'static str>,
    /// Opt-ins the ledger turned on.
    pub enabled: Vec<&'static str>,
    /// Ledger-held live treatments an explicit verification arm restored.
    pub forced: Vec<&'static str>,
}

/// A live seat revisits the same arm on each frame. Only the ordered names
/// and the compiled registry decide which edits to make. Replay the edits on
/// the current AI so flags reset or changed during play are still restored.
#[derive(Clone, Default)]
pub struct LiveLedger {
    forced_on: Vec<&'static str>,
    edits: Vec<fn(&mut AdvancedAi)>,
}

impl LiveLedger {
    /// Apply the ledger after enabling the live universe. Preserve caller order
    /// and repeated enables, including the final choice between versions.
    pub fn apply(&mut self, ai: &mut AdvancedAi, forced_on: &[&'static str]) {
        if self.edits.is_empty() || self.forced_on != forced_on {
            self.edits.clear();
            AdvancedAi::visit_ledger(forced_on, |edit| self.edits.push(edit));
            self.forced_on.clear();
            self.forced_on.extend_from_slice(forced_on);
        }
        for edit in &self.edits {
            edit(ai);
        }
    }
}

impl AdvancedAi {
    /// Bring a bundle to the deployment genome. See the module header.
    pub fn apply_gene_ledger(&mut self) -> GeneLedgerApplied {
        self.apply_gene_ledger_with_forced_live(&[])
    }

    /// Bring a live universe to the deployment genome while restoring only
    /// named ledger-held live treatments for a deliberately labeled
    /// verification arm. Callers must validate names before this point; an
    /// unrecognized, host-only, or already-deployed tag is ignored here rather
    /// than becoming a back door around the ledger.
    pub fn apply_gene_ledger_with_forced_live(&mut self, forced_on: &[&str]) -> GeneLedgerApplied {
        Self::visit_ledger(forced_on, |edit| edit(self))
    }

    fn visit_ledger(
        forced_on: &[&str],
        mut edit: impl FnMut(fn(&mut AdvancedAi)),
    ) -> GeneLedgerApplied {
        let mut applied = GeneLedgerApplied::default();
        let requested = requested_treatment(forced_on);
        // What the bundle had on — every live gene and the production genes —
        // the ledger may hold off; what it had off — the opt-ins — the ledger
        // may turn on.
        for gene in super::GENES
            .iter()
            .filter(|gene| gene.live() || gene.production())
        {
            if default_on(gene) != Some(false) {
                continue;
            }
            let tag = gene.tag;
            if gene.live() && requested(tag) {
                applied.forced.push(tag);
            } else {
                edit(gene.disable);
                applied.withheld.push(tag);
            }
        }
        for gene in super::GENES.iter().filter(|gene| gene.opt_in()) {
            if default_on(gene) == Some(true) {
                edit(gene.enable);
                applied.enabled.push(gene.tag);
            } else if requested(gene.tag) {
                // The one route an arena-priced gene has to the live board
                // before the whole-game screen answers. See
                // `ledger_held_opt_in`.
                edit(gene.enable);
                applied.forced.push(gene.tag);
            }
        }
        // A forced arm is an explicit request to seat the named gene, not just
        // to add its row to the deployment list. Some opt-ins are mutually
        // exclusive versions of one behavior: `border-parity` and
        // `border-parity-2` both clear the deployed `border-parity-3` when
        // enabled. The registry loop above is in canonical order, so a later
        // deployed version used to silently clear an earlier forced version;
        // the arm was labeled on while the flag that drove decisions was off.
        // Re-apply the explicit names after the deployment genome is complete,
        // with caller order deciding if an arm deliberately names more than
        // one member of such a family. Keep the same validation boundary as
        // the loops above so a direct library caller cannot force a host-only
        // or unknown tag around the ledger.
        for &tag in forced_on {
            let held = |gene: &&super::Gene| held_live(gene) || held_opt_in(gene);
            if let Some(gene) = super::gene(tag).filter(held) {
                edit(gene.enable);
            }
        }
        applied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_live_edits_follow_the_current_arm_and_restore_changed_flags() {
        let mut ledger = LiveLedger::default();
        let mut seat = AdvancedAi::new();
        let alarms =
            |ai: &AdvancedAi| (ai.conversion_majority_alarm, ai.conversion_majority_alarm_2);
        let first = "conversion-majority-alarm";
        let next = "conversion-majority-alarm-2";
        for forced in [
            &[][..],
            &[first, next],
            &[next, first],
            &[first, "unknown", first, "counter-in-lane"],
            &[],
        ] {
            for previous in [true, false] {
                let mut direct = AdvancedAi::new();
                for ai in [&mut direct, &mut seat] {
                    ai.enable_live_bridge_universe();
                    // The previous decision can leave either version selected.
                    ai.conversion_majority_alarm = previous;
                    ai.conversion_majority_alarm_2 = !previous;
                }
                direct.apply_gene_ledger_with_forced_live(forced);
                ledger.apply(&mut seat, forced);
                assert_eq!(alarms(&seat), alarms(&direct), "{forced:?}");
            }
        }
    }

    /// The two lookups an agent's seating leans on are read from indexes.
    /// Each must answer what a scan of its list answers, for every tag there
    /// is and for one there is not.
    #[test]
    fn the_indexed_lookups_answer_as_a_scan_of_the_lists_does() {
        let pool = super::super::GENES;
        let tags: std::collections::BTreeSet<_> = pool.iter().map(|gene| gene.tag).collect();
        assert_eq!(tags.len(), pool.len(), "a tag names one gene");
        for tag in pool.iter().map(|gene| gene.tag).chain(["no-such-gene", ""]) {
            let scanned = pool.iter().find(|gene| gene.tag == tag);
            let indexed = super::super::gene(tag);
            assert_eq!(
                scanned.map(|gene| (gene.tag, gene.field)),
                indexed.map(|gene| (gene.tag, gene.field)),
                "{tag}: the gene by its tag"
            );
            assert_eq!(
                table::DEPLOYMENT_GENOME.contains(&tag),
                deployment_default_on(tag),
                "{tag}: in the deployment genome"
            );
        }
        for tag in table::DEPLOYMENT_GENOME {
            assert!(
                deployment_default_on(tag),
                "{tag} is in the deployment genome"
            );
        }
    }

    /// Whether `tag`, or the version that stands in for it, is deployed. A
    /// version also stands in when it clears `tag` on enable
    /// (`cleared_treatments`): with `government-ladder-2` and `-3` both on in
    /// the ledger, the collapse keeps `-3` only. Before this, a batch that
    /// turned `-3` on beside `-2` failed both ledger tests (#8277, 12-18),
    /// and the publisher stopped behind it.
    fn deployment_lists_tag_or_its_family_member(deployed: &[&str], tag: &str) -> bool {
        if deployed.contains(&tag) {
            return true;
        }
        if deployed
            .iter()
            .any(|candidate| cleared_treatments(candidate).contains(&tag))
        {
            return true;
        }
        let Some(family) = mutually_exclusive_family(tag) else {
            return false;
        };
        deployed
            .iter()
            .any(|candidate| mutually_exclusive_family(candidate) == Some(family))
    }

    #[test]
    fn a_version_cleared_by_a_deployed_successor_counts_as_listed() {
        let collapsed =
            active_treatment_versions(vec!["government-ladder-2", "government-ladder-3"], &[]);
        assert_eq!(collapsed, vec!["government-ladder-3"]);
        assert!(deployment_lists_tag_or_its_family_member(
            &collapsed,
            "government-ladder-2"
        ));
        assert!(!deployment_lists_tag_or_its_family_member(
            &collapsed,
            "naval-recon-2"
        ));
    }

    /// The generated table and `docs/gene_ledger.json` are two writings of
    /// one measurement; `tools/genes.py write` produces both.
    #[test]
    fn the_generated_table_matches_the_json_ledger() {
        let json: serde_json::Value =
            serde_json::from_str(include_str!("../../../docs/gene_ledger.json"))
                .expect("docs/gene_ledger.json parses");
        assert_eq!(
            json["rules"]["deployment_policy"].as_str(),
            Some(table::DEPLOYMENT_POLICY),
            "the JSON ledger and the generated table were written under different policies"
        );
        let genome = json["rules"]["deployment_genome"]
            .as_array()
            .expect("deployment_genome array");
        assert_eq!(genome.len(), table::DEPLOYMENT_GENOME.len());
        for (json_tag, rust_tag) in genome.iter().zip(table::DEPLOYMENT_GENOME) {
            assert_eq!(json_tag.as_str(), Some(*rust_tag));
        }
        let pins = json["rules"]["operator_default_on"]
            .as_array()
            .expect("operator_default_on array");
        assert_eq!(
            pins.len(),
            table::OPERATOR_DEFAULT_ON.len(),
            "the JSON ledger and the generated table hold different operator pins"
        );
        for (json_tag, rust_tag) in pins.iter().zip(table::OPERATOR_DEFAULT_ON) {
            assert_eq!(json_tag.as_str(), Some(*rust_tag));
        }
        let holds = json["rules"]["operator_default_off"]
            .as_array()
            .expect("operator_default_off array");
        assert_eq!(
            holds.len(),
            table::OPERATOR_DEFAULT_OFF.len(),
            "the JSON ledger and the generated table hold different operator holds"
        );
        for (json_tag, rust_tag) in holds.iter().zip(table::OPERATOR_DEFAULT_OFF) {
            assert_eq!(json_tag.as_str(), Some(*rust_tag));
        }
        let columns = json["rules"]["batch_columns"]
            .as_object()
            .expect("batch_columns object");
        assert_eq!(columns.len(), table::BATCH_COLUMNS.len());
        for (tag, rust_columns) in table::BATCH_COLUMNS {
            let json_columns = columns[*tag].as_array().expect("three columns");
            assert_eq!(json_columns.len(), BATCH_RULE_WINDOW, "{tag}");
            for (json_column, rust_column) in json_columns.iter().zip(rust_columns) {
                assert_eq!(
                    json_column.as_i64(),
                    rust_column.map(i64::from),
                    "{tag}: a batch column differs between the table and the JSON"
                );
            }
            let decision = json["rules"]["batch_decisions"][*tag]
                .as_str()
                .expect("decision");
            let expected = match batch_rule(rust_columns) {
                BatchRule::On => "on",
                BatchRule::Off => "off",
                BatchRule::Remove => "remove",
            };
            assert_eq!(
                decision, expected,
                "{tag}: the two languages read the rule differently"
            );
        }
        let genes = json["genes"].as_array().expect("genes array");
        assert_eq!(
            genes.len(),
            gene_ledger().len(),
            "the Rust table and the JSON ledger hold different gene counts; run \
             `python3 tools/genes.py write`"
        );
        for entry in genes {
            let tag = entry["tag"].as_str().expect("tag");
            let row = ledger_verdict(tag)
                .unwrap_or_else(|| panic!("{tag} is in the JSON ledger but not the table"));
            assert_eq!(
                row.verdict.as_str(),
                entry["verdict"].as_str().expect("verdict"),
                "{tag}: verdict differs between the table and the JSON"
            );
            assert_eq!(
                row.default_on,
                entry["default_on"].as_bool().expect("default_on"),
                "{tag}: default differs between the table and the JSON"
            );
            for (column, recorded) in [
                ("wins_last_10k", row.wins_last_10k),
                ("wins_prior_10k", row.wins_prior_10k),
            ] {
                assert_eq!(
                    recorded.map(i64::from),
                    entry[column].as_i64(),
                    "{tag}: {column} differs between the table and the JSON"
                );
            }
            for (column, recorded) in [
                ("win_diff_pp", row.win_diff_pp),
                ("posterior_pp", row.posterior_pp),
                ("posterior_se_pp", row.posterior_se_pp),
            ] {
                assert_eq!(
                    recorded,
                    entry[column].as_f64(),
                    "{tag}: {column} differs between the table and the JSON"
                );
            }
        }
    }

    /// The family a tag belongs to: `<base>-<n>` with `n >= 2` and `<base>`
    /// itself a gene is version `n` of `<base>` (`tools/genes.py::families_of`).
    fn family_base(tag: &'static str) -> &'static str {
        match tag.rsplit_once('-') {
            Some((base, version))
                if version.parse::<u32>().is_ok_and(|n| n >= 2)
                    && super::super::gene(base).is_some() =>
            {
                base
            }
            _ => tag,
        }
    }

    /// ★ THE MIRROR: a normal deployment follows the batch rule plus pins;
    /// a reporting-only publication retains the preceding selected genome.
    /// Both forms keep one version per family and agree with every generated
    /// verdict row, so a displayed historical batch cannot silently rewrite
    /// the live defaults.
    #[test]
    fn the_default_follows_the_batch_rule() {
        let retained = deployment_policy() == "operator-retained-selection";
        assert!(
            retained || deployment_policy() == "batch-rule+operator-pins",
            "unknown generated deployment policy: {}",
            deployment_policy()
        );
        let genome = table::DEPLOYMENT_GENOME;
        let mut sorted = genome.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, genome, "the deployment genome is sorted and unique");
        if retained {
            for tag in genome {
                assert!(screenable(tag), "{tag} is retained but not screenable");
                assert_eq!(
                    ledger_default_on(tag),
                    Some(true),
                    "{tag} is retained but not enabled by the runtime ledger"
                );
            }
            let mut per_family: std::collections::BTreeMap<&str, usize> =
                std::collections::BTreeMap::new();
            for tag in genome {
                *per_family.entry(family_base(tag)).or_default() += 1;
            }
            assert!(
                per_family.values().all(|&count| count == 1),
                "a retained deployment has more than one version in a family: {per_family:?}"
            );
        } else {
            let mut rule_on_by_family: std::collections::BTreeMap<&str, Vec<&str>> =
                std::collections::BTreeMap::new();
            for (tag, columns) in table::BATCH_COLUMNS {
                assert!(
                    screenable(tag),
                    "{tag}: only a screenable gene has batch columns"
                );
                let call = batch_rule(columns);
                // ⭐ A pin is on and a hold is off above the rule's answer,
                // which `call` still is.
                let on =
                    (call == BatchRule::On || operator_pinned_on(tag)) && !operator_pinned_off(tag);
                let family = family_base(tag);
                if family == *tag {
                    assert_eq!(
                        genome.contains(tag),
                        on,
                        "{tag}: {columns:?} reads {call:?} (pinned on: {}, held off: {}), but the \
                         generated genome disagrees",
                        operator_pinned_on(tag),
                        operator_pinned_off(tag)
                    );
                } else if on {
                    rule_on_by_family.entry(family).or_default().push(tag);
                }
                if on && family != *tag {
                    continue;
                }
                if family != *tag {
                    assert!(
                        !genome.contains(tag),
                        "{tag}: neither the rule nor a pin turns this version on, yet it ships"
                    );
                }
            }
            for tag in genome {
                assert!(
                    batch_columns(tag).is_some() || operator_pinned_on(tag),
                    "{tag} ships but no reporting batch priced it; the rule turns on only priced genes"
                );
                assert!(
                    batch_columns(tag).map(batch_rule) == Some(BatchRule::On)
                        || operator_pinned_on(tag),
                    "{tag} ships but neither the rule nor an operator pin turns it on"
                );
                assert!(
                    !operator_pinned_off(tag),
                    "{tag} ships but the operator holds it off"
                );
                assert_eq!(
                    ledger_default_on(tag),
                    Some(true),
                    "{tag} is in the genome but not enabled by the runtime ledger"
                );
            }
            for (family, versions) in &rule_on_by_family {
                let shipped: Vec<&str> = versions
                    .iter()
                    .copied()
                    .filter(|v| genome.contains(v))
                    .collect();
                let base_ships = genome.contains(family);
                assert_eq!(
                    shipped.len() + usize::from(base_ships && !versions.contains(family)),
                    1,
                    "family {family}: the rule or a pin turns on {versions:?}; exactly one version \
                     ships"
                );
            }
        }
        let measured_on = gene_ledger().iter().filter(|row| row.default_on).count();
        assert!(
            measured_on <= genome.len(),
            "the measured subset cannot contain more defaults than the genome"
        );
        for row in gene_ledger() {
            assert_eq!(
                row.default_on,
                deployment_default_on(row.tag),
                "{}: the verdict row and the genome disagree",
                row.tag
            );
            assert_eq!(
                ledger_default_on(row.tag),
                screenable(row.tag).then_some(row.default_on),
                "host-only rows stay outside the runtime deployment policy"
            );
        }
    }

    /// ⭐ THE OPERATOR'S PINS: each named gene ships, the rule's own answer for
    /// it is still published, and a pin never rescues a gene the rule removes
    /// from the pool.
    ///
    /// ⚠ What the rule reads for a pinned gene is not an invariant and does
    /// not belong here. This doc used to say all nine were genes the rule read
    /// off at clause 4; that held for the eight hours between the pins landing
    /// (#2536) and the batch published in #2551, which turned seven of the
    /// nine on by itself. `batch_columns` and the ledger's
    /// `rules.batch_decisions` carry today's answer, regenerated with every
    /// batch. A comment cannot.
    #[test]
    fn the_operator_pins_ship_above_the_rule() {
        let retained = deployment_policy() == "operator-retained-selection";
        let pins = operator_pins();
        let mut sorted = pins.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, pins, "the operator's pins are sorted and unique");
        for tag in pins {
            assert!(
                screenable(tag),
                "{tag} is pinned on but the screen cannot price it; a pin is a screenable \
                 gene's tag"
            );
            assert!(
                operator_pinned_on(tag),
                "{tag} is in the pin list but operator_pinned_on says otherwise"
            );
            assert!(
                deployment_default_on(tag),
                "{tag} is pinned on but does not ship"
            );
            assert_eq!(
                ledger_default_on(tag),
                Some(true),
                "{tag} is pinned on but the runtime ledger holds it off"
            );
            if !retained {
                if let Some(columns) = batch_columns(tag) {
                    assert_ne!(
                        batch_rule(columns),
                        BatchRule::Remove,
                        "{tag} is pinned on, but the rule removes it from the gene pool; a pin \
                     decides a default, never whether the code exists"
                    );
                }
            }
        }
        // A pin over a gene no batch has priced ships on its name alone. The
        // operator may well mean exactly that, and on 2026-08-26 did:
        // `barbarian-settler-capture` was asked for by name after the live
        // seat fortified beside a free settler for twenty turns
        // (civvis-20260826T194422Z), before any reporting batch had run.
        //
        // ⚠⚠ This used to be a hand-written `PINNED_BEFORE_PRICING` list that
        // a pin had to be named in, and it deadlocked the publication of the
        // very batch that priced the gene: the scheduler regenerates the
        // generated artifacts and cannot edit source. The condition is now
        // derived — a pin is either priced, or it is one the ranking marks
        // *(unmeasured)* — so it clears itself when the column arrives.
        for tag in pins {
            if batch_columns(tag).is_none() {
                assert!(
                    ledger_verdict(tag).is_none(),
                    "{tag} has no batch column, so it must be awaiting measurement"
                );
            }
        }
    }

    /// ⭐ THE OPERATOR'S HOLDS: each named gene stays out of the genome
    /// whatever its columns read, the rule's own answer for it is still
    /// published, and no gene is named by both lists.
    #[test]
    fn the_operator_holds_stay_out_of_the_genome() {
        let holds = operator_holds();
        let mut sorted = holds.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted, holds, "the operator's holds are sorted and unique");
        for tag in holds {
            assert!(
                screenable(tag),
                "{tag} is held off but the screen cannot price it; a hold is a screenable \
                 gene's tag"
            );
            assert!(
                operator_pinned_off(tag),
                "{tag} is in the hold list but operator_pinned_off says otherwise"
            );
            assert!(
                !operator_pinned_on(tag),
                "{tag} is named both on and off by the operator; a gene belongs to one list"
            );
            assert!(
                !deployment_default_on(tag),
                "{tag} is held off but ships anyway"
            );
            assert_eq!(
                ledger_default_on(tag),
                Some(false),
                "{tag} is held off but the runtime ledger turns it on"
            );
        }
    }

    /// ★ The rule's one action the tool cannot take itself: a gene below −10
    /// in all three batches leaves the gene pool. Until its code is cut this
    /// test — like `genes.py check` — fails and names it.
    #[test]
    fn no_gene_is_due_for_removal() {
        if deployment_policy() == "operator-retained-selection" {
            return;
        }
        let due: Vec<&str> = table::BATCH_COLUMNS
            .iter()
            .filter(|(_, columns)| batch_rule(columns) == BatchRule::Remove)
            .map(|(tag, _)| *tag)
            .collect();
        assert!(
            due.is_empty(),
            "the batch rule removes {due:?} from the gene pool (below {BATCH_RULE_REMOVE_BELOW} \
             in all {BATCH_RULE_WINDOW} batches): cut the gene's row, toggles, field, gated \
             branches, tests and fires json, then `python3 tools/genes.py write`"
        );
    }

    /// The rule, clause by clause, on the operator's own numbers.
    #[test]
    fn the_batch_rule_clause_by_clause() {
        use BatchRule::*;
        let rule = |a: Option<i32>, b: Option<i32>, c: Option<i32>| batch_rule(&[a, b, c]);
        // 1. all three below −10 → remove; −10 itself is not below −10.
        assert_eq!(rule(Some(-11), Some(-30), Some(-12)), Remove);
        assert_eq!(rule(Some(-10), Some(-30), Some(-12)), Off);
        assert_eq!(
            rule(Some(-11), Some(-30), None),
            Off,
            "two batches never remove"
        );
        // 2. two or three negative → off, whatever the third reads.
        assert_eq!(rule(Some(-4), Some(4), Some(-3)), Off);
        assert_eq!(rule(Some(200), Some(-1), Some(-1)), Off);
        assert_eq!(rule(Some(-1), Some(-1), None), Off);
        // 3. three positive → on, however small.
        assert_eq!(rule(Some(1), Some(1), Some(1)), On);
        // 4. exactly two of three positive → on only above a mean of 7.
        assert_eq!(rule(Some(-4), Some(23), Some(15)), On);
        assert_eq!(rule(Some(8), Some(5), Some(-12)), Off);
        assert_eq!(
            rule(Some(-4), Some(13), Some(12)),
            Off,
            "mean 7.0 is not above 7"
        );
        assert_eq!(rule(Some(-5), Some(13), Some(13)), Off, "mean 7.0 exactly");
        assert_eq!(rule(Some(-4), Some(13), Some(13)), On, "mean 7.33");
        assert_eq!(
            rule(Some(0), Some(9), Some(34)),
            On,
            "a zero is not negative"
        );
        assert_eq!(
            rule(Some(0), Some(0), Some(34)),
            Off,
            "one positive of three"
        );
        // 5. one or two batches, exactly one positive → on above a mean of 7.
        assert_eq!(rule(Some(26), None, None), On);
        assert_eq!(rule(Some(7), None, None), Off, "7 is not above 7");
        assert_eq!(rule(Some(16), Some(-1), None), On);
        assert_eq!(rule(Some(-33), Some(7), None), Off);
        assert_eq!(rule(Some(15), Some(0), None), On);
        // 6. two batches both positive → on.
        assert_eq!(rule(Some(16), Some(8), None), On);
        assert_eq!(rule(Some(1), Some(1), None), On);
        // 7. otherwise off: nothing priced, or zeros.
        assert_eq!(rule(None, None, None), Off);
        assert_eq!(rule(Some(0), None, None), Off);
        assert_eq!(rule(Some(0), Some(0), Some(0)), Off);
        assert_eq!(rule(Some(-5), None, None), Off);
    }

    /// Every screenable gene has a default the rule decided, including a gene
    /// no batch has priced yet (off); a Firaxis-only flag has no instrument
    /// and is left alone.
    #[test]
    fn screenable_genes_have_an_explicit_default_and_host_only_flags_are_untouched() {
        assert_eq!(
            ledger_default_on("live-trader-route"),
            None,
            "Firaxis-only: untouched"
        );
        assert!(!screenable("live-trader-route"));
        for repair in super::super::genes::repair_tags() {
            assert!(screenable(repair));
            assert!(
                ledger_default_on(repair).is_some(),
                "{repair}: a screenable gene always has a default"
            );
        }
        assert_eq!(ledger_default_on("no-such-gene"), None);
    }

    /// Every ledger tag is a gene the repository knows, so a renamed
    /// treatment cannot leave a stale verdict governing nothing.
    #[test]
    fn every_ledger_tag_names_a_known_gene() {
        for row in gene_ledger() {
            assert!(
                super::super::gene(row.tag).is_some(),
                "ledger row {} names no gene in the registry",
                row.tag
            );
        }
    }

    /// The deployment genome is the universe minus the genes the ledger
    /// holds off, plus the opt-ins the batch rule turns on.
    #[test]
    fn apply_gene_ledger_applies_the_batch_rule_selection_to_live_and_opt_in_genes() {
        let mut ai = AdvancedAi::new();
        ai.enable_live_bridge_universe();
        let applied = ai.apply_gene_ledger();
        for tag in super::super::GENES
            .iter()
            .filter(|gene| gene.live() || gene.production())
            .map(|gene| gene.tag)
        {
            match ledger_default_on(tag) {
                Some(false) => assert!(applied.withheld.contains(&tag), "{tag} should be withheld"),
                _ => assert!(!applied.withheld.contains(&tag), "{tag} should stand"),
            }
        }
        for tag in super::super::GENES
            .iter()
            .filter(|gene| gene.opt_in())
            .map(|gene| gene.tag)
        {
            assert_eq!(
                applied.enabled.contains(&tag),
                ledger_default_on(tag) == Some(true),
                "{tag}: an opt-in is enabled exactly when the batch rule says on"
            );
        }
        // The published deployment list is the universe minus the withheld
        // plus the enabled opt-ins — the same arithmetic, from the tags.
        let deployed = deployment_treatments();
        for tag in &applied.withheld {
            assert!(
                !deployed.contains(tag),
                "{tag} is withheld yet listed as deployed"
            );
        }
        for tag in &applied.enabled {
            assert!(
                deployment_lists_tag_or_its_family_member(&deployed, tag),
                "{tag} is enabled yet neither it nor its active family member is listed as deployed"
            );
        }
        for tag in super::super::genes::live_tags() {
            assert_eq!(
                deployed.contains(&tag),
                ledger_default_on(tag) != Some(false),
                "{tag}: deployed exactly unless the ledger holds it off"
            );
        }
    }

    /// A rule that is asked for is reported as forced and stays on; asking for one that ships,
    /// or for a production rule that is held off, changes nothing.
    #[test]
    fn what_is_asked_for_is_forced_only_where_it_may_be() {
        let pool = super::super::GENES;
        let off = |gene: &&super::super::Gene| ledger_default_on(gene.tag) == Some(false);
        let held = pool.iter().filter(|gene| gene.live()).find(off).unwrap();
        let production = pool.iter().filter(|gene| gene.production()).find(off);
        let ships = pool
            .iter()
            .find(|gene| gene.opt_in() && ledger_default_on(gene.tag) == Some(true))
            .unwrap();
        let mut asked = vec![held.tag, ships.tag];
        asked.extend(production.map(|gene| gene.tag));
        let plain = AdvancedAi::new().apply_gene_ledger();
        let applied = AdvancedAi::new().apply_gene_ledger_with_forced_live(&asked);
        assert_eq!(applied.forced, [held.tag]);
        let without = |tags: &[&'static str]| -> Vec<_> {
            tags.iter()
                .copied()
                .filter(|tag| *tag != held.tag)
                .collect()
        };
        assert!(plain.withheld.contains(&held.tag));
        assert_eq!(applied.withheld, without(&plain.withheld));
        assert_eq!(applied.enabled, plain.enabled);
    }

    /// ★ EVERY HOST-ONLY GENE SHIPS ON. `enable_live_bridge_universe` turns on
    /// every `live()` gene and `apply_gene_ledger` holds off only a tag whose
    /// `ledger_default_on` is `Some(false)`, which a host-only row never
    /// returns — so the `off` that `genes.py list` used to print for those
    /// rows was membership in `deployment_genome`, not the seat's default.
    /// `tools/genes.py live_arm` mirrors exactly these rules for the live
    /// screen's arm dealing (`docs/LIVE_SCREEN.md`); `tools/test_genes.py`
    /// (`TheLiveArm`) holds the Python half against the same registry and
    /// ledger, this holds the Rust half.
    #[test]
    fn every_host_only_gene_ships_on_and_the_arm_rules_are_the_pythons() {
        let deployed = deployment_treatments();
        let mut seat = AdvancedAi::new();
        seat.enable_live_bridge();
        for gene in super::super::GENES.iter() {
            let tag = gene.tag;
            if gene.host_only() {
                assert_eq!(
                    ledger_default_on(tag),
                    None,
                    "{tag}: no screen prices a host-only row"
                );
                assert!(deployed.contains(&tag), "{tag}: a host-only row ships on");
                assert!(
                    !ledger_held_live_treatment(tag),
                    "{tag}: nothing holds it off"
                );
            }
            if gene.live() {
                assert_eq!(
                    deployed.contains(&tag),
                    ledger_default_on(tag) != Some(false),
                    "{tag}: a live gene is on unless the ledger holds it off"
                );
            } else if gene.opt_in() {
                let expected_on = ledger_default_on(tag) == Some(true);
                let listed = deployed.contains(&tag)
                    || (expected_on && deployment_lists_tag_or_its_family_member(&deployed, tag));
                assert_eq!(
                    listed, expected_on,
                    "{tag}: an opt-in is on only when the ledger turns it on"
                );
                assert_eq!(
                    ledger_held_opt_in(tag),
                    ledger_default_on(tag) != Some(true),
                    "{tag}: a held opt-in is exactly one the ledger does not turn on"
                );
            } else {
                assert!(
                    !deployed.contains(&tag),
                    "{tag}: a production gene is not a treatment"
                );
            }
        }
    }

    #[test]
    fn tracked_wins_pp_compares_versioned_families_on_the_reporting_window() {
        let cat_v1 = tracked_wins_pp("campus-adjacency-threshold").expect("cat v1 reading");
        let cat_v2 = tracked_wins_pp("campus-adjacency-threshold-2").expect("cat v2 reading");
        assert!(
            (cat_v1 - (-2.0 / 100.0)).abs() < 1e-9,
            "expected -0.02 pp from [-3, -4, 1], got {cat_v1}"
        );
        assert!(
            (cat_v2 - (16.0 / 300.0)).abs() < 1e-9,
            "expected +0.0533 pp from [9, 4, 3], got {cat_v2}"
        );
        assert!(
            cat_v2 > cat_v1,
            "v2 ({cat_v2}) must outrank v1 ({cat_v1}) on the active 3-batch window"
        );

        let bp_v1 = tracked_wins_pp("battle-planner").expect("battle-planner v1 reading");
        let bp_v2 = tracked_wins_pp("battle-planner-2").expect("battle-planner v2 reading");
        let bp_v3 = tracked_wins_pp("battle-planner-3").expect("battle-planner v3 reading");
        assert!(
            (bp_v3 - (13.0 / 300.0)).abs() < 1e-9,
            "expected +0.0433 pp from [7, 6, 0], got {bp_v3}"
        );
        assert!(bp_v3 > bp_v1 && bp_v3 > bp_v2);
        assert_eq!(tracked_wins_pp("not-a-registered-gene-tag"), None);
    }
}

#[cfg(test)]
mod forced_family_tests;
#[cfg(test)]
mod pingala_family_tests;
