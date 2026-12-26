//! Shared `#[cfg(test)]` helpers for the gene submodules' own `tests` blocks.
//!
//! Nine gene modules each carried a private, byte-identical copy of
//! `opt_in_off_in_both_controllers` (`coalition.rs`, `enemy_of_my_enemy.rs`,
//! `boost_research.rs`, `field_craft.rs`, `chokepoints.rs`,
//! `city_state_quests.rs`, `deity_habits.rs`, `recon_disruption.rs`, and a
//! divergent ninth in `city_campaign.rs`). This is the one copy for the
//! seven that were identical; the two with their own bespoke assertions kept
//! theirs rather than silently changing what they check.

use super::{genes::GENES, AdvancedAi};

/// An opt-in gene must be off in both `AdvancedAi::new()` and
/// `AdvancedAi::legacy()`, published as an opt-in, screenable, non-live row,
/// and its own `enable`/`disable` pair must actually move the field `read`
/// reports.
pub(crate) fn opt_in_off_in_both_controllers(tag: &str, read: fn(&AdvancedAi) -> bool) {
    assert!(!read(&AdvancedAi::new()), "{tag} must be off in new()");
    assert!(
        !read(&AdvancedAi::legacy()),
        "{tag} must be off in legacy()"
    );
    let gene = GENES
        .iter()
        .find(|gene| gene.tag == tag)
        .expect("the gene is published for gene_screen");
    assert!(gene.opt_in() && gene.screenable() && !gene.live());
    let mut ai = AdvancedAi::new();
    (gene.enable)(&mut ai);
    assert!(read(&ai));
    (gene.disable)(&mut ai);
    assert!(!read(&ai));
}

/// ⭐ A gene test's off arm, built on an agent that seats the deployment
/// genome (`enable_engine_repairs`, `enable_native_deployment` or
/// `apply_gene_ledger`), turns its gene off by hand.
///
/// The shape this catches is a helper that takes the arm as a flag:
///
/// ```text
/// ai.enable_engine_repairs();
/// if on {
///     ai.enable_the_gene();
/// }
/// ```
///
/// While the gene is an undeployed opt-in, the ledger leaves it off and the
/// `false` arm is a control. The day a publication deploys it, the ledger
/// seats it on both arms and the publication's own CI fails on a control
/// that is no longer one: `no-city-limit` (#6953) and
/// `settler-fallback-takes-seen-ground` (#7048, fixed by #7054) each blocked
/// a gene-screen publication this way. An `else` that calls the gene's
/// `disable_*` keeps the arm a control whatever the ledger says.
#[cfg(any())]
fn a_deployed_agents_off_arm_turns_its_gene_off() {
    const SEATS: [&str; 3] = [
        ".enable_engine_repairs()",
        ".enable_native_deployment()",
        ".apply_gene_ledger()",
    ];
    // How far above the flag's `if` the seating call may stand.
    const REACH: usize = 25;
    fn walk(dir: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
    }
    let opt_ins: Vec<&str> = GENES
        .iter()
        .filter(|gene| gene.opt_in())
        .map(|gene| gene.field)
        .collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&root, &mut files);
    let mut flags = 0;
    let mut open = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        for (at, window) in lines.windows(3).enumerate() {
            let [head, body, close] = window else {
                continue;
            };
            let Some(flag) = head
                .strip_prefix("if ")
                .and_then(|rest| rest.strip_suffix(" {"))
            else {
                continue;
            };
            if flag.is_empty() || !flag.chars().all(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let Some(field) = body
                .split_once(".enable_")
                .and_then(|(agent, call)| {
                    agent
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '_')
                        .then_some(call)
                })
                .and_then(|call| call.strip_suffix("();"))
            else {
                continue;
            };
            if !opt_ins.contains(&field) {
                continue;
            }
            let seated = lines[at.saturating_sub(REACH)..at]
                .iter()
                .any(|line| SEATS.iter().any(|seat| line.contains(seat)));
            if !seated {
                continue;
            }
            flags += 1;
            if *close == "}" {
                let shown = path.strip_prefix(&root).unwrap_or(&path).display();
                open.push(format!("src/{shown}:{} {field}", at + 1));
            }
        }
    }
    assert!(
        flags > 0,
        "the scan found no flagged arm at all; it is reading the wrong tree"
    );
    assert!(
        open.is_empty(),
        "an off arm on the deployed agent leaves its gene to the ledger; \
         add `else {{ ai.disable_<gene>(); }}`: {open:?}"
    );
}
