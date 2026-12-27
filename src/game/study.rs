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

    /// Learn the technology under study if what went into it is its price.
    pub(super) fn finish_paid_technology(&mut self, pid: usize) -> bool {
        let Some(tech) = self.players[pid].research.clone() else {
            return false;
        };
        let cost = self.tech_cost(&tech);
        let player = &mut self.players[pid];
        if player.research_progress < cost {
            return false;
        }
        player.research = None;
        let first = player.techs.insert(Name::new(&tech));
        player.research_overflow += player.research_progress - cost;
        player.research_progress = 0.0;
        self.note(
            pid,
            "Science",
            format!("researched {}", pretty(&tech)),
            None,
        );
        self.apply_tree_completion(pid, true, &tech, first);
        if first {
            self.share_team_technology_boost(pid, &tech);
        }
        for city in self.player_city_ids(pid) {
            self.modernize_unit_queue(pid, city);
        }
        self.drop_obsolete_production(pid);
        true
    }

    /// Complete the civic under study if what went into it is its price.
    pub(super) fn finish_paid_civic(&mut self, pid: usize) -> bool {
        let Some(civic) = self.players[pid].civic.clone() else {
            return false;
        };
        let cost = self.civic_cost(&civic);
        let player = &mut self.players[pid];
        if player.civic_progress < cost {
            return false;
        }
        player.civic = None;
        let first = player.civics.insert(Name::new(&civic));
        player.civic_overflow += player.civic_progress - cost;
        player.civic_progress = 0.0;
        self.note(
            pid,
            "Culture",
            match crate::pedia::title_in("civics", &civic) {
                name if name.starts_with("The ") => format!("completed {name} civic"),
                name => format!("completed the {name} civic"),
            },
            None,
        );
        self.apply_tree_completion(pid, false, &civic, first);
        true
    }

    /// Culture that went into a civic, however it was paid, raises the count of
    /// home tourists. An arena has no Culture economy.
    pub(super) fn count_culture_spent(&mut self, pid: usize, spent: f64) {
        if !self.is_arena() && !self.players[pid].is_minor {
            self.players[pid].culture_lifetime += spent;
        }
    }
}
