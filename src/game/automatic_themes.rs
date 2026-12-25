//! Kristina's halls theme themselves (`TRAIT_LEADER_KRISTINA_AUTO_THEME`).
//!
//! A building with three or more slots for Great Works, and a Wonder with two
//! or more (`AUTO_THEME_AT_LEAST_3_SLOTS` and `AUTO_THEME_AT_LEAST_2_SLOTS`), is
//! themed once every slot is filled, whoever made the works. A themed hall pays
//! each of its works in full, repeated artists too, and doubles it all
//! (`THEMED_YIELD_MODIFIER` and `THEMED_TOURISM_MODIFIER`, 100 each).
//!
//! Read in a logged game she led: the Queen's Bibliotheque went from 15 Culture
//! to 36 with its sixth work, and an Art Museum with three works by one artist
//! paid 18 where another civilization's pays 5. An Amphitheater's two slots are
//! too few: it paid 4 for two works.

use super::*;

/// The halls of one city that theme themselves.
#[derive(Default)]
pub(super) struct AutomaticThemes {
    pub halls: Vec<Name>,
    /// For each of the city's works, whether one of `halls` holds it.
    holds: Vec<bool>,
}

impl AutomaticThemes {
    /// Whether the city's work at `place` hangs in one of the halls.
    pub(super) fn hold(&self, place: usize) -> bool {
        self.holds.get(place).copied().unwrap_or(false)
    }
}

/// Whether a slot of the kind `slot` takes a work of the kind `work`.
fn takes(slot: &str, work: &str) -> bool {
    match slot {
        "any" => work != "artifact",
        "art" => matches!(work, "art" | "religious_art"),
        _ => slot == work,
    }
}

/// A work's Culture and Faith before anything scales them.
pub(super) fn printed_yields(piece: &GreatWorkPiece) -> (f64, f64) {
    match piece.kind.as_str() {
        "writing" if piece.doubles_tourism => (4.0, 0.0),
        "writing" => (2.0, 0.0),
        "art" | "religious_art" | "artifact" => (3.0, 0.0),
        "music" => (4.0, 0.0),
        "relic" => (0.0, 4.0),
        _ => (0.0, 0.0),
    }
}

impl Game {
    /// Whether `pid`'s halls theme themselves. Kristina is Sweden's one leader,
    /// so her trait goes with the civilization's.
    pub(super) fn themes_its_own_halls(&self, pid: usize) -> bool {
        self.has_ability(pid, "nobelinstitution")
    }

    /// The halls of `city` that theme themselves, and which of `pieces`, the
    /// works it houses, they hold.
    ///
    /// The host says where it keeps ours. Elsewhere works move freely inside a
    /// city, so the halls with the most slots are filled first, and those with
    /// slots for any work last, from what the others leave.
    pub(super) fn automatic_themes(
        &self,
        city: &City,
        pieces: &[GreatWorkPiece],
    ) -> AutomaticThemes {
        let mut themes = AutomaticThemes::default();
        if pieces.len() < 2 || !self.themes_its_own_halls(city.owner) {
            return themes;
        }
        let buildings = city
            .buildings
            .iter()
            .filter(|hall| {
                !city.pillaged_buildings.contains(*hall)
                    && self.building_district_is_active(city, **hall)
            })
            .map(|hall| (*hall, &self.rules.buildings[*hall].great_work_slots, 3));
        let wonders = city
            .wonders
            .keys()
            .map(|hall| (*hall, &self.rules.wonders[*hall].great_work_slots, 2));
        let mut halls: Vec<(Name, Vec<&str>)> = buildings
            .chain(wonders)
            .filter_map(|(hall, slots, least)| {
                let slots: Vec<&str> = slots
                    .iter()
                    .flat_map(|(kind, count)| {
                        std::iter::repeat_n(kind.as_str(), (*count).max(0) as usize)
                    })
                    .collect();
                (slots.len() >= least).then_some((hall, slots))
            })
            .collect();
        halls.sort_by_shared(|a, b| {
            let any = |slots: &[&str]| slots.contains(&"any");
            any(&a.1)
                .cmp(&any(&b.1))
                .then_with(|| b.1.len().cmp(&a.1.len()))
        });

        themes.holds = vec![false; pieces.len()];
        let host_says = pieces.iter().any(|piece| piece.kept_in.is_some());
        for (hall, slots) in halls {
            let mut hung: Vec<usize> = Vec::with_capacity(slots.len());
            if host_says {
                hung.extend((0..pieces.len()).filter(|at| pieces[*at].kept_in == Some(hall)));
            } else {
                for slot in &slots {
                    let work = (0..pieces.len()).find(|at| {
                        !themes.holds[*at]
                            && !hung.contains(at)
                            && takes(slot, pieces[*at].kind.as_str())
                    });
                    hung.extend(work);
                }
            }
            if hung.len() >= slots.len() {
                for work in hung {
                    themes.holds[work] = true;
                }
                themes.halls.push(hall);
            }
        }
        themes
    }

    /// How many of `pid`'s buildings and Wonders are themed.
    pub(super) fn themed_buildings(&self, pid: usize) -> i64 {
        let housed = self.housed_great_work_pieces(pid);
        housed
            .iter()
            .filter(|(_, pieces)| pieces.len() >= 2)
            .map(|(city, pieces)| self.great_work_extras(pid, *city, pieces.as_slice()).themed)
            .sum::<usize>() as i64
    }
}

#[cfg(test)]
mod tests;
