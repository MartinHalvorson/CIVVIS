//! The command line: which recording to read, which agent plays it, and what is asked.

use std::str::FromStr;

use super::*;

const USAGE: &str = "usage: civvis-orders --mirror <run-dir> [--turn N] [--serve] \
     [--audit-orders <orders.jsonl>] [--audit-host-moves] [--audit-previews] [--audit-builds] \
     [--capture-inputs <new-directory>]";

pub(super) struct Options {
    /// The words themselves, for the diagnostics that have flags of their own.
    pub(super) args: Vec<String>,
    pub(super) recording: Recording,
    /// The turn a single answer or a diagnostic is about; the newest when absent.
    pub(super) turn: Option<u32>,
    pub(super) victory: String,
    /// A named deployment planner from the same roster as the site.
    pub(super) workshop: Option<&'static civvis::strategies::PlayerStrategy>,
    /// `--table tourist,jack:me,holy`: who else of ours plays in this game. See
    /// `civvis::strategies::sit_at`.
    pub(super) table: Option<String>,
    /// `--with stacked-escort --with settler-stack-discipline`: treatments the ledger
    /// holds off, on in this arm alone.
    pub(super) forced_on: Vec<&'static str>,
    /// `--without come-ashore --without camp-party`.
    pub(super) withheld: Vec<String>,
    pub(super) war_from_plan: bool,
    /// One process for a whole game, asked a turn a line.
    pub(super) serve: bool,
    /// Build the board anew each turn. See [`Session`].
    pub(super) fresh_board: bool,
    /// Answer a single turn as the live process would that first sees the game there:
    /// the opening is played, and what the host builds is our plan. A fresh agent
    /// otherwise plays its opening book in the middle of the game.
    pub(super) resumed: bool,
    /// The AI's reasons, on stderr. They tell "it chose nothing" from "it never came to
    /// the question".
    pub(super) explain: bool,
    /// Off with `--no-city-fire-memory` or `CIVVIS_NO_CITY_FIRE_MEMORY=1`.
    pub(super) city_fire_memory: bool,
}

impl Options {
    /// Read `args`, and refuse a name that does not exist before any board is read: a
    /// typo found on turn 1 of a four-hour game is found too late.
    pub(super) fn read(args: Vec<String>) -> Result<Self, String> {
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        let every = |flag: &str| -> Vec<String> {
            let pairs = args.windows(2).filter(|pair| pair[0] == flag);
            pairs.map(|pair| pair[1].clone()).collect()
        };
        let Some(run) = arg_text(&args, "--mirror") else {
            return Err(USAGE.to_string());
        };
        refuse_retired_strategy_flag(&args)?;
        let workshop = if has("--workshop-agent") {
            let names = every("--workshop-agent");
            let [name] = names.as_slice() else {
                return Err("expected one --workshop-agent id".into());
            };
            if ["--victory", "--industry-first", "--with", "--without"]
                .iter()
                .any(|flag| has(flag))
            {
                return Err("--workshop-agent already specifies the plan and genome".into());
            }
            Some(
                civvis::strategies::find(name)
                    .filter(|row| {
                        row.id == name && row.chassis == civvis::strategies::Chassis::Deployment
                    })
                    .ok_or_else(|| format!("not a Workshop deployment agent: {name}"))?,
            )
        } else {
            None
        };
        let forced_on = forced_live_treatments(&every("--with"))?;
        let withheld = every("--without");
        if let Some(tag) = forced_on
            .iter()
            .find(|tag| withheld.iter().any(|treatment| treatment == *tag))
        {
            return Err(format!(
                "{tag:?} cannot be both --with and --without in one live arm"
            ));
        }
        Ok(Options {
            recording: Recording::of_run(&run, &args)?,
            turn: arg_number(&args, "--turn"),
            victory: match workshop {
                Some(row) => row
                    .target
                    .map_or("civvis", |target| target.as_str())
                    .to_owned(),
                None => arg_text(&args, "--victory").unwrap_or_else(|| DEFAULT_VICTORY.to_string()),
            },
            workshop,
            table: arg_text(&args, "--table"),
            forced_on,
            withheld,
            war_from_plan: has("--war-from-plan"),
            serve: has("--serve"),
            fresh_board: has("--fresh-board"),
            resumed: has("--resumed"),
            explain: has("--explain"),
            city_fire_memory: !has("--no-city-fire-memory")
                && !mirror::CityFireMemory::disabled_by_env(),
            args,
        })
    }

    pub(super) fn has(&self, flag: &str) -> bool {
        self.args.iter().any(|arg| arg == flag)
    }

    pub(super) fn arm(&self) -> DecisionArm<'_> {
        DecisionArm {
            roster_plan: self.workshop.is_some(),
            war_from_plan: self.war_from_plan,
            forced_on: &self.forced_on,
            withheld: &self.withheld,
        }
    }
}

/// The word after `flag`.
pub(super) fn arg_text(args: &[String], flag: &str) -> Option<String> {
    args.iter()
        .position(|value| value == flag)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

/// The number after `flag`; `None` too when the word is no number.
pub(super) fn arg_number<T: FromStr>(args: &[String], flag: &str) -> Option<T> {
    arg_text(args, flag)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Result<Options, String> {
        Options::read(words.iter().map(|word| word.to_string()).collect())
    }

    fn refusal(words: &[&str]) -> String {
        let words = [&["--mirror", "/no/such/run"], words].concat();
        read(&words).err().expect("a refused command line")
    }

    #[test]
    fn a_bare_command_line_plays_the_default_victory_on_the_newest_turn() {
        let options = read(&["--mirror", "/no/such/run"]).unwrap();
        assert_eq!(options.victory, DEFAULT_VICTORY);
        assert_eq!(options.turn, None);
        assert!(!options.serve && !options.fresh_board && !options.resumed);
        assert!(options.forced_on.is_empty() && options.withheld.is_empty());
        assert!(options.recording.load(None).is_none());
    }

    #[test]
    fn the_flags_that_repeat_keep_every_word() {
        let line = ["--without", "come-ashore", "--turn", "40", "--without", "x"];
        let options = read(&[&["--mirror", "/no/such/run"], &line[..]].concat()).unwrap();
        assert_eq!(options.withheld, ["come-ashore", "x"]);
        assert_eq!(options.turn, Some(40));
    }

    #[test]
    fn a_wrong_command_line_is_refused_before_a_board_is_read() {
        assert_eq!(read(&[]).err().unwrap(), USAGE);
        assert_eq!(read(&["--mirror"]).err().unwrap(), USAGE);
        assert!(refusal(&["--strategy", "old"]).contains("retired"));
        assert!(refusal(&["--with", "no-such-gene"]).contains("no-such-gene"));
        assert!(refusal(&["--assume-seat", "wings"]).contains("wings"));
        let gene = civvis::ai::GENES
            .iter()
            .find(|gene| forced_live_treatments(&[gene.tag.to_string()]).is_ok())
            .expect("a gene that a live arm can turn on");
        let both = refusal(&["--with", gene.tag, "--without", gene.tag]);
        assert!(both.contains("cannot be both"), "{both}");
    }

    #[test]
    fn the_agent_is_refused_for_a_name_that_does_not_exist() {
        let agent = |line: &[&str]| {
            let words = [&["--mirror", "/no/such/run"], line].concat();
            live_agent(&read(&words).unwrap()).err()
        };
        assert_eq!(agent(&[]), None);
        assert!(agent(&["--victory", "religous"])
            .unwrap()
            .contains(VICTORY_LANES));
        assert!(agent(&["--without", "x"])
            .unwrap()
            .contains("unknown --without"));
    }
}
