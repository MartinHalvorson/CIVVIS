//! Which genes the seats draw, and how often each of them is on.

use super::options::{named, refuse, Run};
use super::*;

pub(super) struct GeneDraw {
    /// Every gene of the build, in genome order.
    pub(super) tags: Vec<String>,
    /// Whether each gene is one this batch prices.
    pub(super) screened: Vec<bool>,
    /// The versions of one gene, of which a seat plays at most one.
    pub(super) families: Vec<Vec<usize>>,
    pub(super) p_on: f64,
    pub(super) p_default_on: f64,
    /// How often each gene is on. One that is not screened keeps its default.
    pub(super) probabilities: Vec<f64>,
    /// ⭐ THE FIDELITY RUN: every seat plays the genome the ladder ships.
    ///
    /// A screen draws each seat's genome — a default-on gene at
    /// `--p-default-on`, the rest at `--p-on` — because pricing a gene needs
    /// seats on both sides of it. That makes every measured seat a NEIGHBOUR of
    /// the deployment genome and none of them the deployment genome itself,
    /// which is fine for a screen and wrong for the one question
    /// `civ6_trajectory_fidelity.py` asks: does a simulated game go the way a
    /// live one does? The live seat plays exactly one genome.
    ///
    /// An unscreened gene is already pinned to its deployment state by
    /// `on_probabilities` (1.0 on, 0.0 off), so this needs no new genome
    /// machinery: it screens NOTHING, which the ordinary path refuses on
    /// purpose, and every seat falls through to the shipped genome.
    pub(super) deployment_genome: bool,
}

impl GeneDraw {
    pub(super) fn from_args(args: &[String], genes: &[Gene]) -> GeneDraw {
        let deployment_genome = present(args, "--deployment-genome");
        let p_on = real(args, "--p-on", P_ON);
        let p_default_on = real(args, "--p-default-on", P_DEFAULT_ON);
        if !deployment_genome {
            for (name, p) in [("--p-on", p_on), ("--p-default-on", p_default_on)] {
                if !(p > 0.0 && p < 1.0) {
                    refuse(format!(
                        "{name} must be strictly between 0 and 1 (both arms need seats), got {p}"
                    ));
                }
            }
        }
        let list = text(args, "--genes");
        let screened = if deployment_genome {
            if list.is_some() {
                refuse("--deployment-genome screens nothing, so --genes cannot be given with it");
            }
            vec![false; genes.len()]
        } else {
            let screened = match list {
                None => vec![true; genes.len()],
                Some(list) => genes_named(&list, genes),
            };
            if !screened.contains(&true) {
                refuse("nothing to screen");
            }
            screened
        };
        let tags: Vec<String> = genes.iter().map(|gene| gene.tag.to_string()).collect();
        let families = families_of(&tags);
        for family in &families {
            refuse_a_family_that_cannot_be_priced(family, genes, &screened);
        }
        let probabilities = on_probabilities(genes, &screened, p_on, p_default_on, &families);
        GeneDraw {
            tags,
            screened,
            families,
            p_on,
            p_default_on,
            probabilities,
            deployment_genome,
        }
    }

    /// Every seat's genome in game `game`. The index decides the draw and the
    /// rival chairs as well as the map seed.
    pub(super) fn genomes(&self, run: &Run, profile: &Profile, game: usize) -> Vec<Vec<bool>> {
        // ⭐ A `random` rival plays every screened gene at one half — the
        // draw's own machinery, a flat prior.
        let random_rivals = profile.rivals
            && !profile.faithful
            && !profile.oldguard
            && rival_kind(run.seed(game)) == "random";
        let one_half: Vec<f64> = self
            .probabilities
            .iter()
            .zip(&self.screened)
            .map(|(&p, &screened)| if screened { 0.5 } else { p })
            .collect();
        let players = profile.players;
        (0..players)
            .map(|seat| {
                let random = random_rivals
                    && rival_offset(players, game, profile.rival_chairs, seat).is_some();
                let probabilities = if random {
                    &one_half
                } else {
                    &self.probabilities
                };
                draw_genome(
                    run.start_seed,
                    game,
                    profile.draw_stride.max(players),
                    seat,
                    probabilities,
                    &self.families,
                )
            })
            .collect()
    }
}

/// The genes a `--genes` list names, by tag or by field.
fn genes_named(list: &str, genes: &[Gene]) -> Vec<bool> {
    let is = |gene: &Gene, name: &str| gene.tag == name || gene.field == name;
    let wanted: Vec<&str> = named(list).collect();
    for name in &wanted {
        if !genes.iter().any(|gene| is(gene, name)) {
            refuse(format!(
                "unknown gene {name:?}; `gene_screen --list` names them"
            ));
        }
    }
    genes
        .iter()
        .map(|gene| wanted.iter().any(|name| is(gene, name)))
        .collect()
}

fn refuse_a_family_that_cannot_be_priced(family: &[usize], genes: &[Gene], screened: &[bool]) {
    let base = genes[family[0]].tag;
    // ⭐ At most three versions of a gene at a time: the fourth waits for the
    // third-best to leave (`tools/genes.py versions --add <base>`).
    if family.len() > MAX_VERSIONS {
        refuse(format!(
            "{base} has {} versions; at most {MAX_VERSIONS} at a time — drop the third-best by \
             tracked wins before adding another (`python3 tools/genes.py versions --add {base}`)",
            family.len()
        ));
    }
    // ⚠ A version screened without its family measures nothing: a sibling held
    // ON at its default forces every screened version off (the family is one
    // level per seat), so the row comes back +0.0 and reads as inert. Versions
    // are priced in the standard batch beside everything else; a probe that
    // names one must name them all.
    let tags = |keep: &dyn Fn(usize) -> bool| -> String {
        family
            .iter()
            .filter(|&&i| keep(i))
            .map(|&i| genes[i].tag)
            .collect::<Vec<_>>()
            .join(",")
    };
    let probed = tags(&|i| screened[i]);
    let held_on = tags(&|i| !screened[i] && genes[i].default_on);
    if !probed.is_empty() && !held_on.is_empty() {
        refuse(format!(
            "{probed} is a version of {base}, and {held_on} is held on at its default: a held-on version \
             forces its siblings off, so screen the family together — --genes {}",
            tags(&|_| true)
        ));
    }
}
