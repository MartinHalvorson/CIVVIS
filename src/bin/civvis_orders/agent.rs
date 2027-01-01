//! Which agent plays the seat: the victory it aims at and the genes it plays with.

use civvis::ai::AdvancedAi;
use civvis_foundation::fast_map::FastSet;

use super::*;

/// Every value `--victory` accepts, for the usage line and for the launchers
/// that mirror this list in Python.
pub(super) const VICTORY_LANES: &str =
    "civvis|science|culture|religious|diplomatic|domination|score|production|expansion";

/// Direct invocations without `--victory` must agree with the high-level
/// launchers' one central default. The launch chain aims at Science on the
/// operator's 2026-08-30 instruction (see `civ6_play.DEFAULT_CIVVIS_VICTORY`
/// for the evidence trail); keeping a named mirror here prevents a bare
/// recovery or manual invocation from silently reviving an old lane.
pub(super) const DEFAULT_VICTORY: &str = "science";

/// The agent for a `--victory` lane, or `None` if the name is not one.
///
/// The names are those [`civvis::ai::VictoryTarget`] reads, aliases included. A target
/// says what to win by; whom to fight, how large an army and what each city builds stay
/// with CIVVIS. `civvis` names no target and leaves that choice to it as well.
///
/// The Domination seat goes by the name SiegeTheDay (`strategies::live_seat_json`), so
/// it plays that strategy's own plan too.
pub(super) fn victory_lane(victory: &str) -> Option<civvis::ai::AdvancedAi> {
    if matches!(victory, "civvis" | "production" | "expansion") {
        return Some(civvis::ai::AdvancedAi::new());
    }
    let target = victory.parse::<civvis::ai::VictoryTarget>().ok()?;
    let mut ai = civvis::ai::AdvancedAi::targeting(target);
    if target == civvis::ai::VictoryTarget::Domination {
        ai.plan_wars_around_pacts();
    }
    Some(ai)
}

/// What a strategy of civvis.ai also plays with as a computer rival inside Civ VI.
///
/// These settings answer things that only happen there. No simulated game acts on them
/// (`tools/live_only_genes.json`), so neither self-play nor its ranking ever turns one
/// on, and the strategy plays the same games on civvis.ai with and without them. One is
/// partly played there: `person-units-threaten-civilians` also carries a rule for the
/// Settler lens. What it is named for needs a person at the table, which the ranking
/// does not see. The lane plans take theirs from `deploy/live-force-on.txt`,
/// `deploy/hotseat-force-on.txt` and `deploy/lane-force-on/`.
pub(super) const RIVAL_GENES: [&str; 8] = [
    // Civ VI takes a FORTIFY behind the unit's own move and never pays it.
    "fortify-waits-a-turn",
    // The other rivals' offers get an answer, by the seat's own price.
    "own-price-answers-the-deal",
    // A person's soldiers and Scouts can take a Settler in one turn from peace.
    "person-units-threaten-civilians",
    // A later look at the turn still shows the Gold an earlier one spent.
    "purchases-and-founds-go-once-a-turn",
    // Coal or Oil for Research Labs that stand dark (a seat bound for Science).
    "science-power-buys-fuel",
    // Civ VI's own citizens favour Production where a Spaceport is built.
    "space-city-leans-on-production",
    // No Spaceport on ground the sea will take; in the simulator this is no choice.
    "spaceport-above-the-sea",
    // Civ VI lets no Great Person act that shares its tile with another.
    "stacked-great-people-step-apart",
];

/// The agent of a live game, with the names on the command line checked.
///
/// `decide` sets the genes again each turn, which changes nothing. They are set here as
/// well so that [`genome_line`] names the agent that will answer.
pub(super) fn live_agent(options: &Options) -> Result<AdvancedAi, String> {
    let victory = &options.victory;
    let mut ai = if let Some(row) = options.workshop {
        // The roster constructor supplies the target, ballots, fog,
        // chassis and row-specific switches, including the industry plan.
        let mut rival = civvis::strategies::planner_named(row.id)?.0;
        rival.use_workshop_sea_opening();
        for tag in RIVAL_GENES {
            let gene = civvis::ai::gene(tag).ok_or_else(|| format!("no gene tagged {tag}"))?;
            (gene.enable)(&mut rival);
        }
        rival
    } else {
        let mut ai = victory_lane(victory)
            .ok_or_else(|| format!("unknown --victory {victory}; use {VICTORY_LANES}"))?;
        configure_live_bridge(&mut ai, &options.forced_on, &options.withheld)?;
        // The live Score lane is RunUpTheScore (`strategies::live_seat_json`).
        if victory == "score" {
            ai.play_for_points();
        }
        ai
    };
    // The production-first gene is shared. Only HammerTime delays its
    // victory choice. Use the same plan as the tournament seat.
    if victory == "production" || options.has("--industry-first") {
        if victory != "civvis" && victory != "production" {
            return Err("--industry-first requires --victory civvis".into());
        }
        civvis::ai::player::SeatPlan::Production.give(&mut ai);
    }
    if let Some(table) = &options.table {
        civvis::strategies::sit_at(&mut ai, table)?;
    }
    // Hold a Settler's site across a turn it could not move. The host stops our
    // Settlers more often than the engine does, for a unit in the way or a step into a
    // captor's reach. `SETTLER_STALL_LIMIT` lets go of a site it comes no closer to,
    // and the second flag counts a linked escort that walks back and forth.
    ai.settler_commit = true;
    ai.linked_settler_progress = true;
    // The host appoints a Governor on its own time. If the posting sent with it did not
    // last, ask again on the next turn, not at the next Title.
    ai.live_governor_assignment_adapter = true;
    Ok(ai)
}

/// What this process plays with, on one line: a run that does not say so cannot be told
/// from one whose decider was old. `treatments` names the genes that are really on, so
/// a build from before a repair shows a shorter list.
pub(super) fn genome_line(options: &Options, ai: &AdvancedAi) -> serde_json::Value {
    let forced_on = &options.forced_on;
    let (treatments, production_on) = if let Some(row) = options.workshop {
        let (_, enabled) = civvis::strategies::genes_on(row.id).expect("validated deployment row");
        enabled
            .into_iter()
            .partition(|tag| !civvis::ai::gene(tag).unwrap().production())
    } else {
        configured_live_genome(forced_on, &options.withheld)
    };
    // Beside the strategy's own settings, which are the website's to the last one
    // (`tools/workshop_parity.mjs` compares them).
    let only_in_civ6: Vec<&str> = RIVAL_GENES
        .into_iter()
        .filter(|tag| options.workshop.is_some() && !treatments.contains(tag))
        .collect();
    let ledger_withheld: Vec<&str> = civvis::ai::GENES
        .iter()
        .filter(|gene| gene.live())
        .map(|gene| gene.tag)
        .filter(|tag| {
            civvis::ai::ledger_default_on(tag) == Some(false)
                && !forced_on.contains(tag)
                && (options.workshop.is_none() || !treatments.contains(tag))
        })
        .collect();
    serde_json::json!({
        "kind": "genome",
        // The league's named genomes are retired (#2357). `civ6_ladder.decider_genome`
        // still reads these keys.
        "strategy": options.workshop.map_or(match options.victory.as_str() {
            "production" => "foundry",
            "expansion" => "forward",
            "score" => "tally",
            _ if options.has("--industry-first") => "foundry",
            _ => "stock",
        }, |row| row.id),
        "source": if options.workshop.is_some() { "strategies::planner_named" } else { "AdvancedAi::new" },
        "civ": null,
        "strength_bound": null,
        "per_civ": null,
        "lane": null,
        "victory": options.victory,
        "parallel_settlers": ai.parallel_settlers,
        // The supervisor's label, `null` for a build made by hand.
        "revision": civvis::server::runtime_commit_or_none(),
        "treatments": treatments,
        // On in self-play too, so not among the live treatments.
        "production_on": production_on,
        // What a strategy of civvis.ai plays with here and not there.
        "only_in_civ6": only_in_civ6,
        "ledger_withheld": ledger_withheld,
        "forced": forced_on,
    })
}

/// Turn one gene of the live bridge off, for a control arm in a real game.
///
/// Several of these genes can only act there: `closed_borders` and `host_observed`, for
/// example, are filled by the mirror alone, so no headless screen can price them. An
/// unknown name is an error, since a typo would play a control equal to the treatment
/// and report that the gene does nothing.
pub(super) fn withhold_live_treatment(
    ai: &mut civvis::ai::AdvancedAi,
    treatment: &str,
) -> Result<(), String> {
    // The registry holds each gene's switch. A list of our own once missed eleven.
    match civvis::ai::GENES
        .iter()
        .find(|gene| withholdable(gene) && gene.tag == treatment)
    {
        Some(gene) => {
            (gene.disable)(ai);
            Ok(())
        }
        None => Err(format!(
            "unknown --without treatment {treatment:?}; this binary can withhold: {}",
            withholdable_treatments()
        )),
    }
}

/// Whether `--without` can form an off arm for this gene: every live gene
/// (the repairs and the host-only adapters, which ship on), and every opt-in
/// the ledger turns on. An opt-in the ledger leaves off is already off and a
/// production gene has no live control at all, so neither is an arm; naming
/// one stays the hard error above rather than a silent no-op control.
/// `tools/genes.py arm` mirrors this rule in Python so the ladder can assign a
/// screen's arm before a build (`docs/LIVE_SCREEN.md`).
pub(super) fn withholdable(gene: &civvis::ai::Gene) -> bool {
    gene.live()
        || (gene.opt_in() && civvis::ai::gene_ledger::ledger_default_on(gene.tag) == Some(true))
}

/// Every treatment `--without` accepts, in table order, for the usage line.
pub(super) fn withholdable_treatments() -> String {
    civvis::ai::GENES
        .iter()
        .filter(|gene| withholdable(gene))
        .map(|gene| gene.tag)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Resolve the genes an explicit `--with` arm may seat: a ledger-held live
/// treatment to restore, or a held-off production opt-in to add.
///
/// The live universe already set the live flags before the ledger withheld
/// them, so skipping just that withholding restores the exact named gene
/// without a second hand-written enable table. An opt-in was never in that
/// universe — seating one is an addition, and it is the only route a gene
/// priced on the arena has to the live board before the whole-game screen
/// answers (`docs/DOCTRINE_ARENA.md`, "The gate for a tactical gene").
///
/// A caller can also name a treatment that already ships in deployment. That
/// is an idempotent part of a wider profile, not a reason to kill the live
/// decider: retain only the rows that actually change the genome. A list made
/// entirely of deployed rows remains an error, since it is a mislabeled
/// no-op arm rather than a force-on experiment.
pub(super) fn forced_live_treatments(forced: &[String]) -> Result<Vec<&'static str>, String> {
    // A live bundle repeats hundreds of names that already ship. Resolve
    // their common background once, only if it is needed. Selection and
    // duplicate handling still follow the explicit caller order.
    let mut deployment = None;
    let mut selected = Vec::new();
    let mut named = FastSet::default();
    let mut already_deployed = Vec::new();
    for treatment in forced {
        let tag = match civvis::ai::gene(treatment).map(|gene| gene.tag) {
            Some(tag)
                if civvis::ai::gene_ledger::ledger_held_live_treatment(tag)
                    || civvis::ai::gene_ledger::ledger_held_opt_in(tag) =>
            {
                tag
            }
            Some(tag) => {
                // A version the ledger turns on already ships, even when the
                // version collapse runs another member of its family in its
                // place: #8409 turned `settler-shelters-from-the-war-2` on
                // beside `-3`, the collapse kept `-3`, and the compiled force
                // bundle (which names `-2`) refused to start.
                if civvis::ai::gene_ledger::ledger_default_on(tag) == Some(true)
                    || deployment
                        .get_or_insert_with(civvis::ai::gene_ledger::deployment_treatments)
                        .contains(&tag)
                {
                    if named.insert(tag) {
                        already_deployed.push(tag);
                    }
                    continue;
                }
                return Err(format!(
                    "--with treatment {treatment:?} is not a ledger-held live treatment or \
                     held-off opt-in (tag {tag:?}); this binary can force: {}",
                    forceable_live_treatments()
                ));
            }
            None => {
                return Err(format!(
                    "unknown --with treatment {treatment:?}; this binary can force: {}",
                    forceable_live_treatments()
                ));
            }
        };
        if named.insert(tag) {
            selected.push(tag);
        }
    }
    if selected.is_empty() && !already_deployed.is_empty() {
        return Err(format!(
            "--with treatment(s) {} already ship in the deployment genome; name at least one \
             ledger-held live treatment or held-off opt-in to form a distinct arm{}",
            already_deployed
                .iter()
                .map(|tag| format!("{tag:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            host_only_already_on(&already_deployed)
        ));
    }
    Ok(selected)
}

/// The clause a refused `--with` carries when a named row is host-only.
///
/// A `Kind::HostOnly` gene is on in every live seat: `enable_live_bridge_universe`
/// turns on every `live()` gene, and `apply_gene_ledger` withholds only a tag
/// the ledger reads as off, which an unscreened row never is. `genes.py list`
/// printed such rows as `off` (the deployment genome holds only screenable
/// tags), and that reading put host-only tags into `~/.civvis-live-force-on`
/// twice (2026-08-30, 09-01). Say what the seat already plays and which flag
/// moves it. Empty when no named row is host-only.
pub(super) fn host_only_already_on(tags: &[&str]) -> String {
    let host_only: Vec<String> = tags
        .iter()
        .filter(|tag| civvis::ai::gene(tag).is_some_and(|gene| gene.host_only()))
        .map(|tag| format!("{tag:?}"))
        .collect();
    if host_only.is_empty() {
        return String::new();
    }
    format!(
        "; {} {} host-only and already on in every live seat (the live bridge turns on \
         every host-only gene and no screen row can hold one off) — `--without <tag>` \
         is what withholds one",
        host_only.join(", "),
        if host_only.len() == 1 { "is" } else { "are" }
    )
}

/// Every name a live `--with` arm can seat, in canonical registry order.
pub(super) fn forceable_live_treatments() -> String {
    civvis::ai::gene_ledger::forceable_treatments().join(", ")
}

/// Construct the live genome at startup. The default retains
/// `enable_live_bridge` verbatim; an explicit arm begins from the same
/// universe and asks the ledger to leave only validated named rows on.
pub(super) fn configure_live_bridge(
    ai: &mut civvis::ai::AdvancedAi,
    forced_on: &[&str],
    withheld: &[String],
) -> Result<(), String> {
    if forced_on.is_empty() {
        ai.enable_live_bridge();
    } else {
        ai.enable_live_bridge_universe();
        ai.apply_gene_ledger_with_forced_live(forced_on);
    }
    withhold_live_treatments(ai, withheld)
}

/// Explicit controls come last, both at startup and on each decision.
pub(super) fn withhold_live_treatments(
    ai: &mut civvis::ai::AdvancedAi,
    withheld: &[String],
) -> Result<(), String> {
    for treatment in withheld {
        withhold_live_treatment(ai, treatment)?;
    }
    Ok(())
}

/// The configured arm, after validated explicit withholds, recorded at startup.
pub(super) fn configured_live_genome(
    forced_on: &[&str],
    withheld: &[String],
) -> (Vec<&'static str>, Vec<&'static str>) {
    let (mut treatments, production) =
        civvis::ai::gene_ledger::deployment_genes_with_forced_live(forced_on);
    treatments.retain(|tag| !withheld.iter().any(|treatment| treatment.as_str() == *tag));
    (treatments, production)
}

/// `--strategy` named a league genome for this seat to play. The league is
/// retired (#2357): the live seat plays the deployment genome — `AdvancedAi`
/// with the gene ledger applied — and the gene screen prices everything else.
/// A launcher that still passes the flag is told so rather than silently
/// played stock, which is what the old resolver did when its roster was
/// missing.
pub(super) fn refuse_retired_strategy_flag(args: &[String]) -> Result<(), String> {
    match arg_text(args, "--strategy") {
        None => Ok(()),
        Some(want) => Err(format!(
            "--strategy {want} names a league genome, and the league is retired (#2357); the \
             live seat plays the deployment genome. Drop the flag."
        )),
    }
}

#[cfg(test)]
#[path = "sea_opening_tests.rs"]
mod sea_opening_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workshop_uses_each_deployment_planner_and_its_entire_genome() {
        use civvis::strategies::{genes_on, Chassis, ROSTER};
        let read = |name: &str| {
            Options::read(
                ["--mirror", "/absent", "--workshop-agent", name]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            )
        };
        for row in ROSTER {
            let options = read(row.id);
            if row.chassis != Chassis::Deployment {
                assert!(options.is_err());
                continue;
            }
            let options = options.unwrap();
            assert!(options.arm().roster_plan);
            let ai = live_agent(&options).unwrap();
            assert_eq!(ai.victory_target(), row.target);
            let receipt = genome_line(&options, &ai);
            assert_eq!(receipt["strategy"], row.id);
            assert_eq!(receipt["source"], "strategies::planner_named");
            assert_eq!(
                receipt["victory"],
                row.target.map_or("civvis", |v| v.as_str())
            );
            let mut got: Vec<_> = ["production_on", "treatments"]
                .iter()
                .flat_map(|key| receipt[*key].as_array().unwrap())
                .map(|tag| tag.as_str().unwrap())
                .collect();
            let (_, mut expected) = genes_on(row.id).unwrap();
            expected.sort_unstable();
            got.sort_unstable();
            assert_eq!(got, expected);
        }
        for invalid in ["jack@science", "unknown", "jack!no-city-limit", ""] {
            assert!(read(invalid).is_err());
        }
        for conflict in [
            "--industry-first",
            "--victory",
            "--with",
            "--without",
            "--workshop-agent",
        ] {
            assert!(Options::read(
                [
                    "--mirror",
                    "/absent",
                    "--workshop-agent",
                    "jack",
                    conflict,
                    "holy"
                ]
                .into_iter()
                .map(str::to_owned)
                .collect()
            )
            .is_err());
        }
    }

    /// A rival plays with what only a real game needs. The record says so beside the
    /// strategy's own settings, and a lane's plan is left as its lists make it.
    #[test]
    fn a_strategy_of_the_site_gets_what_only_a_real_game_needs() {
        use civvis::strategies::{planner_named, Chassis, ROSTER};
        let read = |words: &[&str]| {
            let words = [&["--mirror", "/absent"], words].concat();
            Options::read(words.into_iter().map(str::to_owned).collect()).unwrap()
        };
        let answers = |ai: &AdvancedAi| {
            [
                ai.fortify_waits_a_turn_enabled(),
                ai.own_price_answers_the_deal_enabled(),
                ai.purchases_and_founds_go_once_a_turn_enabled(),
                ai.space_city_leans_on_production(),
                ai.stacked_great_people_step_apart_on(),
            ]
        };
        for row in ROSTER.iter().filter(|r| r.chassis == Chassis::Deployment) {
            let options = read(&["--workshop-agent", row.id]);
            let ai = live_agent(&options).unwrap();
            assert_eq!(answers(&ai), [true; 5], "{}", row.id);
            assert_eq!(answers(&planner_named(row.id).unwrap().0), [false; 5]);
            let line = genome_line(&options, &ai);
            for tag in RIVAL_GENES {
                let told = ["treatments", "only_in_civ6"]
                    .iter()
                    .filter(|key| line[**key].as_array().unwrap().iter().any(|t| t == tag))
                    .count();
                assert_eq!(told, 1, "{} {tag}", row.id);
            }
        }
        let lane = read(&["--victory", "science"]);
        let ai = live_agent(&lane).unwrap();
        assert_eq!(answers(&ai), [false; 5]);
        assert_eq!(
            genome_line(&lane, &ai)["only_in_civ6"],
            serde_json::json!([])
        );
    }

    #[test]
    fn the_live_openings_keep_their_roster_identity() {
        for (lane, id) in [
            ("score", "tally"),
            ("production", "foundry"),
            ("expansion", "forward"),
        ] {
            let options = Options::read(
                ["--mirror", "/absent", "--victory", lane]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            )
            .unwrap();
            let ai = live_agent(&options).unwrap();
            assert_eq!(
                ai.victory_target(),
                civvis::strategies::find(id).unwrap().target
            );
            assert_eq!(genome_line(&options, &ai)["strategy"], id);
        }
    }

    #[test]
    fn industry_first_is_a_plan_and_cannot_displace_an_assigned_victory() {
        let options = |lane: &str| {
            Options::read(
                ["--mirror", "/absent", "--victory", lane, "--industry-first"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            )
            .unwrap()
        };
        let open = options("civvis");
        let ai = live_agent(&open).unwrap();
        assert_eq!(ai.victory_target(), None);
        assert_eq!(genome_line(&open, &ai)["strategy"], "foundry");
        assert!(live_agent(&options("science")).is_err());
    }
}
