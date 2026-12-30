//! `racer-chart-buys-the-passage`: while `denial-charts-the-racer` hunts a
//! Science racer whose cities we have not all seen, the seat may buy Open
//! Borders from a rival that outguns us.
//!
//! **Why (live Deity, 6 majors, Small Continents, Online; 2026-12-04).** Of
//! 313 Deity games on the ledger (T7/T8) that a rival won on Science, the
//! seat knew none of the winner's cities when the winner's first space
//! points landed in 41, and still none at the end in 30. With no city of
//! theirs known, a Spy has nowhere to travel, so no Disrupt Rocketry can run
//! on the winner however many Spies we hold. In civvis-t7-20261204T154830Z
//! (Theodora, Culture lane, Aztec won on Science at t176) the seat knew 0 of
//! the Aztecs' 12-13 cities from t134 to the end, although the Aztecs had
//! granted us Open Borders from t140 to t160 and `denial-charts-the-racer`
//! named them every turn ("Hunting Aztec's cities"). Their land lay behind
//! Gaul, our western neighbour, whose border was closed to us (we knew none
//! of Gaul's cities either). `passage-waits-past-the-opening` withheld the
//! trade slot's purchase of Gaul's passage 36 times from t84 to t168, every
//! time for military: 3.2 times ours at t84, 1.9 at t144, 1.6 at t168. The
//! one-unit recon force walked south through Khmer instead, 28 turns, and
//! never arrived. Our Spies sat on Listening Post.
//!
//! The passage gate's military clause answers the opening's evidence: rivals
//! that granted us passage at turns 24-42 and declared on us 1 to 14 turns
//! later, all Unfriendly and 1.5 to 5.6 times our military. At Deity nearly
//! every rival fields more than 1.5 times our military for the rest of the
//! game, so after the opening the clause closes every border it meets,
//! including the one between us and the racer.
//!
//! **What the gene does.** While [`AdvancedAi::denial_racer`] names a racer
//! (`denial-charts-the-racer` on, the Science Victory on, a Culture or
//! Domination seat from turn 100 Online or once a met rival is on the
//! Science clock, or a native Science seat once the racer has reached
//! Rocketry and we hold a Spy; and we know fewer of the racer's cities than
//! the host's public count), the passage gate's military clause is waived
//! for every met major, and `find_the_capital_passage_gold` prices third-party
//! met major transit borders at `FIND_CAPITAL_PASSAGE_GOLD` even when
//! `passage-waits-past-the-opening` is off so `unseen-capital-is-unseen` and
//! `raise_passage_ceilings` do not drop or cap the border buy at the 28 Gold
//! book price. Every lane the gate filters then weighs passage
//! again as it does with the gate off: the planner's six-turn trade slot,
//! `culture-keeps-every-border-open`'s lump buys, and the live bridge's
//! passage lane (`find-the-capital`, `siege-buys-the-passage`). The opening
//! clause stays: no passage is bought before turn 80 Online. Once every city
//! of the racer is known, or the chart closes for any other reason, the
//! military clause and book price are back. On the seat's six-turn trade slot,
//! a waiver that frees a rival the clause would have held journals one line
//! naming the racer and those rivals.
//! Off, or with `denial-charts-the-racer` off, nothing changes.
use super::AdvancedAi;
use crate::game::Game;
use crate::think;

impl AdvancedAi {
    /// The Science racer whose chart waives the passage gate's military
    /// clause this turn: `None` with the gene off or when
    /// `denial-charts-the-racer` hunts no racer.
    pub(super) fn racer_chart_waiver(&self, g: &Game, pid: usize) -> Option<usize> {
        if !self.racer_chart_buys_the_passage {
            return None;
        }
        self.denial_racer(g, pid)
    }

    /// One journal line for a turn whose racer chart waived the military
    /// clause for `waived` (the rivals it would otherwise have held).
    pub(super) fn journal_racer_chart_waiver(&self, g: &Game, racer: usize, waived: &[usize]) {
        if waived.is_empty() || !self.journal().wants(crate::reasoning::Level::Decision) {
            return;
        }
        let civ = |pid: usize| {
            g.players
                .get(pid)
                .map(|player| player.civ.to_string())
                .unwrap_or_default()
        };
        let names: Vec<String> = waived.iter().map(|&pid| civ(pid)).collect();
        think!(self.journal(), Diplomacy, Decision,
               "Passage stays open for the racer chart";
               "racer-chart-buys-the-passage: {}'s cities are not all known, so the passage \
                gate's military hold is waived for {}",
               civ(racer), names.join(", "));
    }
}

#[cfg(test)]
mod tests;
