//! Every flag of the command line, once: `--help` prints this table, and a
//! flag that is not in it is refused.

use super::options::refuse;
use super::*;

/// One flag, what follows it, and what it does.
pub(super) struct Flag {
    pub(super) name: &'static str,
    /// The shape of its value, empty for a switch.
    value: &'static str,
    help: &'static str,
}

const fn flag(name: &'static str, value: &'static str, help: &'static str) -> Flag {
    Flag { name, value, help }
}

/// The flags by what they are about, in the order `--help` prints them.
pub(super) const GROUPS: &[(&str, &[Flag])] = &[
    (
        "The batch",
        &[
            flag("--games", "N", "How many games to play."),
            flag("--start-seed", "N", "The map seed of the first game; each game after it takes the next."),
            flag("--slice", "I/N", "Play game I of the batch and every N-th after it, so that N processes with the same flags, each with its own --out, play the batch between them."),
            flag("--target-games", "N", "The size of the whole screen when --append splits it over several runs."),
            flag("--jobs", "N", "How many games to play at once."),
            flag("--out", "PATH", "Where the rows go."),
            flag("--append", "", "Add to the file at --out."),
            flag("--quiet", "", "Print no progress."),
            flag("--trace", "", "Write every major's economy at set turns onto its row, as `trace`."),
            flag("--stop-at", "TURN", "With --trace, leave every game at this turn (a trace turn), for tools/score_games.py to score."),
            flag("--journal", "SEED,...", "Write the reasoning of these seeds' measured and pinned seats to OUT.journal.SEED.txt."),
            flag("--journal-detail", "", "With --journal, keep the working under each decision too (candidates scored, each unit's steps), marked `·`."),
        ],
    ),
    (
        "The draw: which genes each measured seat plays",
        &[
            flag("--genes", "TAG,...", "Screen only these genes; the rest keep their default."),
            flag("--p-on", "P", "How often a gene that is off by default is on."),
            flag("--p-default-on", "P", "How often a gene that is on by default is on."),
            flag("--target-mix", "LANE,...", "The victories the measured seats play for, one drawn for each seat; naming a lane again weights it."),
            flag("--live-genome", "FILE", "Give the unscreened genes the state a live game had them in: a why.log, a run summary or a list of tags. The list is the whole genome, not an addition to the defaults."),
            flag("--host-only-p", "P", "Keep each host-only gene with this probability in every measured seat, and write the ones left out on its row."),
            flag("--seat-genes", "TAG,...", "Genes the measured seats play over their genome, and no rival chair."),
            flag("--lane-genes", "FILE", "Genes a measured seat of each lane plays over its genome: a JSON object of lane to tags."),
            flag("--auto-arms-off", "PERMILLE", "How many in a thousand of the rules a large game without Barbarians arms by itself each measured seat leaves off."),
            flag("--one-of-each-lane", "", "The measured seats of a game play the victories of --target-mix in turn, in an order drawn from its seed."),
            flag("--deployment-genome", "", "Screen nothing: every measured seat plays the genome the ledger ships."),
        ],
    ),
    (
        "The majors' difficulty (the screen's own shape allows both)",
        &[
            flag("--difficulty", "RUNG", "The rung of every game."),
            flag("--difficulty-rotate", "RUNG:WEIGHT,...", "Draw each game's rung from its seed in these shares."),
        ],
    ),
    (
        "The table (a probe: the ledger takes only the standard shape)",
        &[
            flag("--players", "N", "How many majors play."),
            flag("--width", "N", "The width of the map."),
            flag("--height", "N", "The height of the map."),
            flag("--map", "ID", "The kind of map."),
            flag("--city-states", "N", "How many city-states there are."),
            flag("--lobby", "KEY=VALUE,..", "Lobby rows other than the game's own: world-age, start, resources, culture, disasters."),
            flag("--speed", "ID", "The game speed: online, quick, standard, epic or marathon."),
            flag("--turns", "N", "The last turn, in place of the speed's own."),
            flag("--stock-civs", "", "Seat the same civilizations in every game."),
            flag("--victories", "LANE,...", "The victories that can be won."),
            flag("--victory-mask", "rotate:N | cycle:MASK,...", "Close some victories in each game, drawn from its seed: N of the five besides score, or the named masks in turn (lanes joined with +, or none). Still the standard shape."),
            flag("--table-mix", "cpl:N,standard:N", "Deal each game one of two tables from its seed, in these shares: the ten-seat free-for-all of CPL practice, or the standard screen. Still the standard shape."),
            flag("--barbarian-difficulty", "RUNG", "The Barbarians' own rung, in place of Deity's."),
            flag("--no-barbarians", "", "Disable barbarians (matches GAME_NO_BARBARIANS)."),
            flag("--base-ruleset", "ID", "Base ruleset to play under (e.g. civ6, bbg, rise_and_fall, standard, cpl_practice)."),
            flag("--no-native-competitions", "", "Hold no scored competitions, which pay Diplomatic Victory Points."),
            flag("--turn-structure", "simultaneous", "Every seat plans against the board as the turn began: faster, and a different game."),
            flag("--planners", "N", "The threads that plan a simultaneous turn; one for each major unless given."),
        ],
    ),
    (
        "CPL human-realism stressors (a probe, with --table-mix)",
        &[
            flag("--cpl-unstack", "", "On the CPL table, resolve visible stacks first and remember refused settlement sites."),
            flag("--cpl-refuse", "luxuries | pacts | both", "On the CPL table, decline luxury deals, friendships and alliances, or both."),
            flag("--cpl-order-limit", "N", "On the CPL table, submit at most N orders a major turn and confirm policy cards in one hand."),
            flag("--cpl-seconds-per-order", "1-24", "On the CPL table, cap each major's orders by the competitive turn clock at N seconds an order."),
            flag("--cpl-raiders", "1-8", "On the CPL table, seat this many unmeasured ffa-raid early-rusher chairs."),
            flag("--cpl-ffa", "1-8", "On the CPL table, seat this many unmeasured ffa adaptive chairs."),
        ],
    ),
    (
        "A contested field: seats pinned to a victory and not measured",
        &[
            flag("--contested", "", "Pin the usual pursuers, one Diplomatic and one Culture."),
            flag("--contested-field", "LANE,...", "Pin one seat to each of these victories."),
            flag("--contested-field-genes", "lanes | TAG,...", "Genes the pinned seats play over the deployment genome."),
        ],
    ),
    (
        "Rival chairs: seats that play a fixed opponent and are not measured",
        &[
            flag("--rivals", "KIND", "firaxis-mix (a fixed opponent, in turn), firaxis-faithful (the deployment genome on the live field's victories), oldguard (the frozen legacy player) or none."),
            flag("--rival-chairs", "N", "How many chairs the rivals take."),
            flag("--handicap", "all | rivals", "Who plays with the rung's bonuses; `rivals` exempts the measured seats, as a live game does."),
            flag("--seat-civ", "CIV", "The civilization of every measured seat."),
            flag("--seat-pace", "", "The measured seats settle at the live seat's pace, which masks any gene that changes expansion."),
            flag("--exp", "NAME,...", "EXPERIMENT: what every measured seat is given (src/game/exp_space_gifts.rs)."),
            flag("--seat-cheat-level", "1-6", "Give the measured seats this level of bonuses (Deity's own is 4)."),
            flag("--rival-rung", "RUNG | -N", "The chairs take another rung's yield bonus: this one, or N below the game's."),
            flag("--rival-pace", "", "The faithful chairs settle at the live rivals' pace."),
            flag("--rival-lanes", "LANE:WEIGHT,...", "The victories the faithful chairs play for, in these shares."),
            flag("--rival-mod", "NAME", "The AI mod whose rules the chairs play under: rhai-5, rhai-5-live, rhai-5-moods or rhai-5-sieges."),
            flag("--rival-victory-pace", "PCT", "What a space project costs the chairs."),
            flag("--rival-late-science", "PCT", "The share of their Science the chairs keep late in the game."),
            flag("--rival-live-yields", "", "The chairs' citizens yield what the live rivals' do."),
            flag("--rival-space-floor", "TECHS", "The technologies a chair needs before a space project."),
            flag("--rival-luxury-sales", "PCT", "How often a chair sells a measured seat a luxury."),
            flag("--rival-no-era-boosts", "", "The chairs get no free Eurekas and Inspirations at a new era."),
            flag("--rival-war-pace", "PCT", "How readily the chairs declare war on a measured seat, against the live rate."),
            flag("--rival-peace-rate", "PERMILLE", "How often a chair accepts a measured seat's offer of peace."),
            flag("--rival-walls", "PCT", "The share of a chair's cities that may raise walls."),
            flag("--rival-host-tactics", "", "The chairs' land units near a measured seat fight as the live game's do."),
            flag("--rival-sieges", "", "With --rival-host-tactics: Civ VI's own AI takes cities as often as it does at live Deity."),
            flag("--chair-tactics-census", "", "Record how the chairs fight on each measured row."),
            flag("--rival-apostle-attacks", "HEALTHY:HURT", "The chances, in percent, a chair takes to attack a measured seat's religious unit."),
            flag("--rival-statue", "PCT:FROM-TO", "In this share of games the chairs may build the Statue of Liberty, from a turn drawn between these."),
            flag("--rival-contests-diplomacy", "", "The chairs contest the leader of the Diplomatic race."),
            flag("--no-host-join", "", "The measured seats do not join the World Congress as the live game's seat does."),
            flag("--assigned-lanes-stay", "", "A measured seat assigned Religion, Science, Culture or Diplomacy never leaves it for another victory, and one assigned Domination leaves it only at the live clock; it opens and answers a rival's faith as a live seat does."),
            flag("--no-measured-pacts", "", "The measured seats sign no friendship or alliance with each other, as at a filmed Hot Seat table."),
        ],
    ),
    (
        "One game of a batch again, as a diagnosis (give the batch's own flags too)",
        &[
            flag("--replay-game", "INDEX", "Play only this game of the batch, counted from zero, into a new --out."),
            flag("--replay-flip", "SEAT:TAG", "Turn one gene over on one measured seat."),
            flag("--replay-family", "SEAT:TAG=on|off", "Play exactly this version of a gene, or none of its family, on one measured seat."),
            flag("--replay-target", "SEAT:LANE", "Give one measured seat another victory to play for, or `civvis`."),
        ],
    ),
    (
        "The same games the slow way, to check the planner's kept yields",
        &[
            flag("--no-kept-yields", "", "Work out every city yield afresh."),
            flag("--audit-kept-yields", "", "Work out every kept yield again, and stop on a difference."),
        ],
    ),
    (
        "Without playing",
        &[
            flag("--analyze", "PATH ...", "The table of the rows in these files."),
            flag("--json", "OUT", "With --analyze: write the summary the ledger reads."),
            flag("--interactions", "", "With --analyze: the pairs of genes that change each other's effect."),
            flag("--denial", "", "With --analyze: how each gene changes the pursuers' wins."),
            flag("--top", "N", "With --analyze: how many rows those two tables print."),
            flag("--by-civ", "TAG", "With --analyze: one gene's effect for each civilization."),
            flag("--mask", "KEY", "With --analyze: only the games that closed exactly these victories, such as diplomatic+religious, or none."),
            flag("--list", "", "Every gene, with its default and its verdict."),
            flag("--help", "", "This text."),
        ],
    ),
];

/// The flags of the paired designs. Each of them sized or shaped a batch, so
/// it is refused with what replaced it.
const RETIRED: [&str; 10] = [
    "--pairs",
    "--target-pairs",
    "--anchor-pairs",
    "--design",
    "--single-seat",
    "--field",
    "--baseline",
    "--p-helps",
    "--p-hurts",
    "--p-unresolved",
];

/// ⚠ AN UNKNOWN FLAG IS REFUSED, NOT IGNORED. One this build does not know
/// used to be skipped in silence, and the run went ahead as a different
/// screen. On 11-05 three reads of `capital-keeps-its-defender-2` passed
/// `--rival-war-pace 200 --rival-walls 55 --seat-civ Korea` to builds without
/// #4429's harness: two ran the uncalibrated field and every seat was a
/// shuffled civ, and their opposite-signed results were taken for noise.
pub(super) fn check(args: &[String]) -> Result<(), String> {
    if let Some(retired) = args.iter().find(|arg| RETIRED.contains(&arg.as_str())) {
        return Err(format!(
            "{retired} belonged to the paired designs, which are gone: every seat now draws its own \
             genome independently. Size the batch with --games N (one game = {SCREEN_PLAYERS} seats at \
             the screen) and tune the draw with --p-on / --p-default-on."
        ));
    }
    let unknown = unknown(args);
    if unknown.is_empty() {
        return Ok(());
    }
    Err(format!(
        "gene_screen: unknown flag(s) {}: this build does not read them, and \
         ignoring them would run a different screen (see --help)",
        unknown.join(" ")
    ))
}

/// The words of the command line that look like flags and are none.
pub(super) fn unknown(args: &[String]) -> Vec<&str> {
    args.iter()
        .map(String::as_str)
        .filter(|arg| arg.starts_with("--") && all().all(|flag| flag.name != *arg))
        .collect()
}

fn all() -> impl Iterator<Item = &'static Flag> {
    GROUPS.iter().flat_map(|(_, flags)| flags.iter())
}

/// Print the flags, and stop.
pub(super) fn usage() -> ! {
    refuse(help())
}

fn help() -> String {
    let mut text = wrapped(
        "",
        &format!(
            "gene_screen --games N --out PATH plays the screen: {SCREEN_PLAYERS} majors on \
             {SCREEN_WIDTH}x{SCREEN_HEIGHT} continents with {SCREEN_CITY_STATES} city-states at \
             Online speed, every victory open, shuffled civilizations, a genome drawn for each \
             seat, majors at {} and barbarians at {SCREEN_BARBARIAN_DIFFICULTY}. \
             docs/GENE_SCREEN.md explains the design.",
            civvis::game::default_difficulty(),
        ),
    );
    for (title, flags) in GROUPS {
        text += &format!("\n{title}\n");
        for flag in *flags {
            text += &format!("  {}\n", format!("{} {}", flag.name, flag.value).trim_end());
            text += &wrapped("      ", flag.help);
        }
    }
    text
}

/// `text` in lines that fit a terminal, each behind `indent`.
fn wrapped(indent: &str, text: &str) -> String {
    let mut lines = vec![indent.to_string()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("there is always a line");
        if line.len() > indent.len() && line.len() + 1 + word.len() > TERMINAL {
            lines.push(format!("{indent}{word}"));
            continue;
        }
        if line.len() > indent.len() {
            line.push(' ');
        }
        line.push_str(word);
    }
    lines.join("\n") + "\n"
}

/// The longest line of the help, in characters.
const TERMINAL: usize = 88;

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    /// Every flag the screen's code names, with the file that names it.
    fn read_by_the_screen() -> BTreeMap<String, String> {
        let bin = concat!(env!("CARGO_MANIFEST_DIR"), "/src/bin");
        let mut files = vec![std::path::PathBuf::from(format!("{bin}/gene_screen.rs"))];
        for entry in std::fs::read_dir(format!("{bin}/gene_screen")).expect("the screen's modules")
        {
            files.push(entry.expect("a module").path());
        }
        let mut read = BTreeMap::new();
        for path in files {
            let name = path.to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name.ends_with("/flags.rs")
            {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("a module is text");
            let own = source
                .split("\n#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or(&source);
            // A flag is read as the second argument of a call on `args`.
            for call in ["args, \"--", "arg == \"--"] {
                for (at, _) in own.match_indices(call) {
                    let flag: String = own[at + call.len()..]
                        .chars()
                        .take_while(|c| *c != '"')
                        .collect();
                    read.insert(format!("--{flag}"), name.clone());
                }
            }
        }
        read
    }

    #[test]
    fn the_help_lists_exactly_the_flags_the_screen_reads() {
        let read = read_by_the_screen();
        for (flag, file) in &read {
            assert!(
                all().any(|known| known.name == flag),
                "{file} reads {flag}, which `flags::GROUPS` does not list"
            );
        }
        for flag in all() {
            assert!(read.contains_key(flag.name), "nothing reads {}", flag.name);
        }
        let listed: BTreeSet<&str> = all().map(|flag| flag.name).collect();
        assert_eq!(listed.len(), all().count(), "a flag is listed twice");
    }

    #[test]
    fn an_unknown_flag_is_refused_and_a_negative_number_is_none() {
        assert!(unknown(&words(
            "--rivals oldguard --rival-rung -2 --seat-civ Indonesia"
        ))
        .is_empty());
        // 11-05: a harness flag this build does not carry, and a misspelling.
        let line = words("--games 12 --rival-moods 3 --gams 3");
        assert_eq!(unknown(&line), ["--rival-moods", "--gams"]);
        assert!(check(&line).unwrap_err().contains("--rival-moods --gams"));
        assert!(check(&words("--games 12")).is_ok());
    }

    #[test]
    fn a_flag_of_the_paired_designs_is_refused_with_what_replaced_it() {
        for retired in RETIRED {
            let why = check(&words(&format!("{retired} 3"))).unwrap_err();
            assert!(why.contains(retired) && why.contains("--games N"), "{why}");
        }
    }

    #[test]
    fn the_help_keeps_to_the_width_of_a_terminal() {
        for line in help().lines() {
            assert!(line.chars().count() <= TERMINAL, "{line}");
        }
    }
}
