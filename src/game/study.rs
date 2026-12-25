//! Science and Culture go into the technology and the civic under study.
//!
//! A turn's yield, a windfall and what an earlier study left over all fill the
//! node under study up to its price. The rest waits for the next one, and one
//! node of a kind is finished a turn. What has gone into civics is what home
//! tourists are counted from (docs/FIDELITY.md, "Home tourists count Culture
//! spent, not earned").

use super::*;

/// Fill a study up to its price. Returns what it took.
fn fill(progress: &mut f64, price: f64, amount: f64) -> f64 {
    let needed = (price - *progress).max(0.0);
    if amount < needed {
        *progress += amount;
        return amount;
    }
    // A study already worth more than its price, which fell, keeps it all.
    *progress = progress.max(price);
    needed
}

impl Game {
    /// Put `amount` and any Science left over into the technology under study.
    pub(super) fn study_with_science(&mut self, pid: usize, amount: f64) {
        let price = self.players[pid]
            .research
            .as_deref()
            .map(|tech| self.tech_cost(tech));
        let player = &mut self.players[pid];
        player.research_overflow += amount;
        if let Some(price) = price {
            let spare = player.research_overflow;
            player.research_overflow -= fill(&mut player.research_progress, price, spare);
        }
    }

    /// Put `amount` and any Culture left over into the civic under study.
    pub(super) fn study_with_culture(&mut self, pid: usize, amount: f64) {
        let price = self.players[pid]
            .civic
            .as_deref()
            .map(|civic| self.civic_cost(civic));
        let player = &mut self.players[pid];
        player.civic_overflow += amount;
        if let Some(price) = price {
            let spare = player.civic_overflow;
            let spent = fill(&mut player.civic_progress, price, spare);
            player.civic_overflow -= spent;
            self.count_culture_spent(pid, spent);
        }
    }

    /// Culture that went into a civic, however it was paid, raises the count of
    /// home tourists. An arena has no Culture economy.
    pub(super) fn count_culture_spent(&mut self, pid: usize, spent: f64) {
        if !self.is_arena() && !self.players[pid].is_minor {
            self.players[pid].culture_lifetime += spent;
        }
    }
}
