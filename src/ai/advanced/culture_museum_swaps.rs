//! Native Art Museum inventory proposals. Firaxis checks move cooldowns and
//! the native bridge checks city-specific Tourism before issuing a swap.
use super::*;
#[allow(unused_imports)]
use crate::chipcheck::{ChipCmp as _, PlatMath as _};
use crate::mirror::{StateGreatWork, StateSnapshot};
use crate::shared_sort::SharedSort;

fn regular_art(work: &StateGreatWork) -> bool {
    matches!(
        work.object.as_str(),
        "GREATWORKOBJECT_SCULPTURE" | "GREATWORKOBJECT_LANDSCAPE" | "GREATWORKOBJECT_PORTRAIT"
    )
}

fn score(slots: &[Option<&StateGreatWork>]) -> i32 {
    let works: Vec<_> = slots.iter().flatten().collect();
    let artists: BTreeSet<_> = works.iter().map(|w| &w.creator).collect();
    // GreatWorks.xml:329,334: Art Tourism is 2. Buildings.xml:469: nonunique art is 1,
    // full same-object/unique-artist museums double their Great Work Tourism.
    let base = works.len() as i32 + artists.len() as i32;
    if works.len() == 3 && artists.len() == 3 && works.iter().all(|w| w.object == works[0].object) {
        base * 2
    } else {
        base
    }
}

/// Only rank an observed, completed Theater's ground. Unseen terrain never
/// establishes either a safer alternative or an exposed destination.
fn writing_destination_lowland(g: &Game, city: &crate::mirror::StateCity) -> Option<bool> {
    let theater = city
        .districts
        .iter()
        .find(|d| d.kind == "DISTRICT_THEATER" && d.complete)?;
    let pos = crate::hex::offset_to_axial(theater.x, theater.y);
    if !g.host_observed.contains(&pos) {
        return None;
    }
    let tile = g.map.get(pos)?;
    Some(tile.coastal_lowland > 0 || tile.flooded || tile.submerged)
}

impl AdvancedAi {
    /// Preserve writings when Native damage exposes their city to capture.
    /// These are transfer proposals; the host rechecks the danger and slot.
    pub fn native_writing_evacuations(
        &self,
        g: &Game,
        pid: usize,
        state: &StateSnapshot,
    ) -> Vec<(i64, String, i64, i32)> {
        if g.players.get(pid).is_none()
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            || !state.rivals.iter().any(|rival| rival.at_war)
        {
            return Vec::new();
        }
        let usable = |city: &crate::mirror::StateCity| {
            city.buildings.iter().any(|b| b == "BUILDING_AMPHITHEATER")
                && city.great_works.as_ref().is_some_and(|works| {
                    let mut slots = BTreeSet::new();
                    works
                        .iter()
                        .filter(|w| w.building == "BUILDING_AMPHITHEATER")
                        .all(|w| {
                            w.object == "GREATWORKOBJECT_WRITING"
                                && !w.kind.is_empty()
                                && (0..2).contains(&w.slot)
                                && slots.insert(w.slot)
                        })
                })
        };
        let mut sources: Vec<_> = state
            .cities
            .iter()
            .filter(|c| usable(c) && c.damage.is_finite() && c.damage > 0.0)
            .collect();
        sources.sort_by_shared(|a, b| b.damage.chip_cmp(&a.damage).then(a.id.cmp(&b.id)));
        let mut destinations: Vec<_> = state
            .cities
            .iter()
            .filter(|c| {
                usable(c)
                    && c.damage == 0.0
                    && c.loyalty >= 75.0
                    && c.pillaged_buildings.as_ref().is_some_and(|pillaged| {
                        !pillaged.iter().any(|b| b == "BUILDING_AMPHITHEATER")
                    })
            })
            .collect();
        destinations.sort_by_key_shared(|c| (!c.capital, c.id));
        let mut proposals = Vec::new();
        for source in sources {
            // Portugal evacuated Lisbon's two writings to the smaller city
            // ID on t116/117. Equally undamaged Évora had two known empty
            // slots, but Coimbra's sea-exposed Theater disappeared on t143.
            // Keep the stock ordering unless a genuinely available option is
            // known at each end of this comparison.
            let mut available: Vec<_> = destinations
                .iter()
                .copied()
                .filter(|c| c.id != source.id)
                .filter(|c| {
                    c.great_works.as_ref().is_some_and(|works| {
                        works
                            .iter()
                            .filter(|work| work.building == "BUILDING_AMPHITHEATER")
                            .count()
                            < 2
                    })
                })
                .map(|c| (writing_destination_lowland(g, c), c))
                .collect();
            if available.iter().any(|(low, _)| *low == Some(false))
                && available.iter().any(|(low, _)| *low == Some(true))
            {
                available.sort_by_key_shared(|(low, c)| {
                    let rank = match low {
                        Some(false) => 0,
                        None => 1,
                        Some(true) => 2,
                    };
                    (rank, !c.capital, c.id)
                });
            }
            for work in source
                .great_works
                .as_ref()
                .unwrap()
                .iter()
                .filter(|w| w.building == "BUILDING_AMPHITHEATER")
            {
                for (_, dest) in &available {
                    let works = dest.great_works.as_ref().unwrap();
                    for slot in 0..2 {
                        if !works
                            .iter()
                            .any(|w| w.building == "BUILDING_AMPHITHEATER" && w.slot == slot)
                        {
                            proposals.push((source.id, work.kind.clone(), dest.id, slot));
                        }
                    }
                }
            }
        }
        proposals.truncate(16);
        proposals
    }

    /// Ordered, strictly improving inventory proposals, not accepted moves.
    /// Native city multipliers and creation locks are read again by the host.
    /// Religious art has a separate Tourism channel and is left untouched.
    pub fn native_art_museum_swaps(
        &self,
        g: &Game,
        pid: usize,
        state: &StateSnapshot,
    ) -> Vec<(i64, String, i64, i32)> {
        if g.players.get(pid).is_none()
            || self.lane_lost
            || self.active_victory_target(g) != Some(VictoryTarget::Culture)
            // `kristina-fills-to-theme`: Kristina themes any full museum, so
            // the stock theme swaps only reshuffle. See
            // `advanced/kristina_fills_to_theme.rs`.
            || self.kristina_fills_to_theme_on(g, pid)
        {
            return Vec::new();
        }
        let mut museums = Vec::new();
        for city in &state.cities {
            if !city.buildings.iter().any(|b| b == "BUILDING_MUSEUM_ART") {
                continue;
            }
            let Some(works) = &city.great_works else {
                continue;
            };
            let mut slots = vec![None; 3];
            let mut valid = true;
            for work in works.iter().filter(|w| w.building == "BUILDING_MUSEUM_ART") {
                if !regular_art(work)
                    || work.creator.is_empty()
                    || work.kind.is_empty()
                    || !(0..3).contains(&work.slot)
                    || slots[work.slot as usize].is_some()
                {
                    valid = false;
                    break;
                }
                slots[work.slot as usize] = Some(work);
            }
            if valid && slots.iter().any(Option::is_some) {
                museums.push((city.id, slots));
            }
        }
        museums.sort_by_key_shared(|m| m.0);
        let mut proposals = Vec::new();
        for a in 0..museums.len() {
            for b in a + 1..museums.len() {
                for i in 0..3 {
                    for j in 0..3 {
                        let mut left = museums[a].1.clone();
                        let mut right = museums[b].1.clone();
                        let before = score(&left) + score(&right);
                        let x = left[i];
                        let y = right[j];
                        std::mem::swap(&mut left[i], &mut right[j]);
                        let gain = score(&left) + score(&right) - before;
                        if gain <= 0 {
                            continue;
                        }
                        let (src, work, dst, slot) = if let Some(work) = x {
                            (museums[a].0, work, museums[b].0, j)
                        } else if let Some(work) = y {
                            (museums[b].0, work, museums[a].0, i)
                        } else {
                            continue;
                        };
                        proposals.push((gain, src, work.kind.clone(), dst, slot as i32));
                    }
                }
            }
        }
        proposals.sort_by_shared(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| (&a.1, &a.2, &a.3, &a.4).cmp(&(&b.1, &b.2, &b.3, &b.4)))
        });
        proposals
            .into_iter()
            .take(16)
            .map(|(_, src, work, dst, slot)| (src, work, dst, slot))
            .collect()
    }
}

#[cfg(test)]
mod tests;
