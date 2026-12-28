//! Experiment only: what each kind of help is worth to a measured seat before its neighbours come.

use super::*;

/// The turn, and the kind of help: `peace`, `gold` or `units`.
pub static DEFENCE_GIFT: std::sync::OnceLock<(u32, String)> = std::sync::OnceLock::new();
/// What `gold` hands over and what `units` spends, in Gold.
const PURSE: f64 = 800.0;
/// How many turns no major may be at war with the seat under `peace`.
const TREATY: u32 = 80;
/// `units` that found no room are bought over this many turns.
const TURNS_TO_SPEND: u32 = 10;

impl Game {
    pub(super) fn give_defence(&mut self, pid: usize) {
        let Some((turn, kind)) = DEFENCE_GIFT.get() else {
            return;
        };
        if self.turn < *turn || !self.is_handicap_exempt(pid) || !self.players[pid].alive {
            return;
        }
        match kind.as_str() {
            "peace" if self.turn == *turn => self.give_peace(pid),
            "gold" if self.turn == *turn => {
                self.players[pid].gold += PURSE;
                self.count_gift(pid, "defence:gold", PURSE as i64);
            }
            "units" if self.turn < *turn + TURNS_TO_SPEND => self.give_units(pid),
            _ => {}
        }
    }

    fn count_gift(&mut self, pid: usize, key: &str, more: i64) {
        *self.players[pid]
            .counters
            .entry(key.to_string())
            .or_insert(0) += more;
    }

    fn rival_majors(&self, pid: usize) -> Vec<usize> {
        self.players
            .iter()
            .filter(|p| p.id != pid && p.alive && !p.is_minor && !p.is_barbarian && !p.is_free_city)
            .map(|p| p.id)
            .collect()
    }

    fn give_peace(&mut self, pid: usize) {
        for rival in self.rival_majors(pid) {
            if self.at_war.contains(&pair(pid, rival)) {
                self.conclude_peace(pid, rival, Vec::new());
                self.count_gift(pid, "defence:wars-ended", 1);
            }
            let until = self.turn + TREATY;
            self.peace_treaties.insert(pair(pid, rival), until);
        }
    }

    /// The purse goes on soldiers the seat's own cities sell, at their own prices and by the game's
    /// own purchase: the strongest first, by the greater of its two strengths, a shooter before its
    /// equal, in the city nearest to a rival's. Nothing under 7/10 of the strongest on sale.
    fn give_units(&mut self, pid: usize) {
        let rivals = self.rival_majors(pid);
        let theirs: Vec<Pos> = self
            .cities
            .values()
            .filter(|c| rivals.contains(&c.owner))
            .map(|c| c.pos)
            .collect();
        let mut cities = self.player_city_ids(pid).to_vec();
        cities.sort_by_key(|c| {
            (
                theirs
                    .iter()
                    .map(|p| self.wdist(self.cities[c].pos, *p))
                    .min()
                    .unwrap_or(0),
                *c,
            )
        });
        for _ in 0..12 {
            let spent = self.players[pid]
                .counters
                .get("defence:gold")
                .copied()
                .unwrap_or(0) as f64;
            let mut offers: Vec<(i64, bool, usize, u32, Name, f64)> = Vec::new();
            for (rank, &city) in cities.iter().enumerate() {
                for (&unit, spec) in self.rules.units.iter() {
                    if spec.class != "military"
                        || matches!(spec.domain.as_deref(), Some("sea" | "air"))
                        || spec.promotion_class == "siege"
                        || spec.promotion_class == "recon"
                    {
                        continue;
                    }
                    let shooter = spec.ranged_strength > 0.0;
                    let power = spec.strength.max(spec.ranged_strength);
                    let Some(price) = self.unit_purchase_cost(pid, city, &unit, "gold") else {
                        continue;
                    };
                    offers.push((-(power * 10.0) as i64, !shooter, rank, city, unit, price));
                }
            }
            let best = offers.iter().map(|o| o.0).min().unwrap_or(0);
            offers.retain(|o| o.0 * 10 <= best * 7 && o.5 <= PURSE - spent);
            offers
                .sort_by(|a, b| (a.0, a.1, a.2, a.4.as_str()).cmp(&(b.0, b.1, b.2, b.4.as_str())));
            let mut done = false;
            for (_, _, _, city, unit, price) in offers {
                let before = self.players[pid].gold;
                self.players[pid].gold = before.max(0.0) + price + 1.0;
                let sold = self
                    .apply(
                        pid,
                        &Action::Buy {
                            city,
                            unit,
                            formation: 0,
                            currency: "gold".into(),
                        },
                    )
                    .is_ok();
                self.players[pid].gold = before;
                if sold {
                    self.count_gift(pid, "defence:gold", price.ceil() as i64);
                    self.count_gift(pid, "defence:units", 1);
                    if std::env::var_os("DEFENCE").is_some() {
                        eprintln!(
                            "DEFENCE seed {} turn {} {} for {:.0} in city {}",
                            self.seed, self.turn, unit, price, city
                        );
                    }
                    done = true;
                    break;
                }
            }
            if !done {
                return;
            }
        }
    }
}
