//! `saved-work-is-seen` (opt-in): the host's saved work on paused units,
//! buildings, projects and wonders joins the board's saved-work bank.
//!
//! Civilization VI keeps a switched item's progress per city and item, and
//! the native engine models it (`City::production_progress`), so a native
//! board already resumes what it paused (`resume_city_production`) and prices
//! the remaining cost. The live mirror filled that bank for district
//! foundations only (`apply_host_district_progress`), because the menu export
//! carried `pr` for district rows alone. In 38 Emperor/Immortal games on
//! 2026-11-02 the host restored saved work on 382 of 383 resumed Buildings,
//! yet a median 17 paused units, buildings and projects a game were never
//! finished (switched away at a median 55% done), their saved work 4.9-7.9%
//! of all city production, and the resume path fired about once a game.
//!
//! The export now carries `pr` for every unit, building and project row and
//! the mirror keeps the positive readings in `Game::host_saved_work`. Under
//! the gene, before any production writer runs, each of our cities' readings
//! off its queue head overwrite the matching bank entries. A reading the host
//! omits or reports as zero leaves the engine's own entry alone. On a native
//! board the map is empty and the gene does nothing.
//!
//! Wonders joined on 2026-12-23. Until then `resume_city_production`, which puts a
//! paused wonder first because it is contested, never saw one on a live board. In
//! 229 live games, 55 wonders were set aside with five or more turns of play left
//! and never finished, and their cities picked something else on 150 quiet turns
//! while the host still offered the wonder. Hagia Sophia stood two turns from done
//! for 69 turns (`civvis-t11-20261211T192702Z`), a Stonehenge two turns from done
//! for 63 (`civvis-t12-20261220T090235Z`).
//!
//! A wonder goes ahead of everything the resume path weighs, so one the host
//! reported takes an idle queue only when it is close to done, no enemy soldier
//! is near its city and the city has no launch to start
//! ([`AdvancedAi::host_paused_wonder_may_resume`]). Replayed without those three,
//! `civvis-t12-20261214T191336Z` finished a Colosseum at t184 where it had ordered
//! its Mars colony, and at t201 where it had ordered a Mobile SAM with a Bombard
//! three tiles away.
use super::*;

/// Turns from done within which a wonder the host reports as paused is finished.
const PAUSED_WONDER_FINISH_TURNS: f64 = 5.0;
/// An enemy soldier in sight this close to a city keeps its queue for defence.
const PAUSED_WONDER_DANGER_RADIUS: i32 = 5;

/// The wonder a bank key (`wonder:NAME:x,y`) holds work for. The work is the
/// wonder's on whatever plot it is keyed under ([`Game::saved_item_progress`]).
fn wonder_of(key: &str) -> Option<&str> {
    key.strip_prefix("wonder:")?.split(':').next()
}

impl AdvancedAi {
    /// Whether `item`, `turns` from done, may be resumed into `cid`'s idle queue:
    /// always, unless it is a wonder whose paid work the host reported. No board
    /// of the engine's own reports any, so its games are untouched.
    pub(super) fn host_paused_wonder_may_resume(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        item: &Item,
        turns: f64,
    ) -> bool {
        let Item::Wonder { wonder, .. } = item else {
            return true;
        };
        let reported = g.host_saved_work.get(&cid).is_some_and(|rows| {
            rows.keys()
                .any(|key| wonder_of(key) == Some(wonder.as_str()))
        });
        if !reported {
            return true;
        }
        let city = g.cities[&cid].pos;
        let vision = g.player_vision_frame(pid);
        turns <= PAUSED_WONDER_FINISH_TURNS
            && !g.units.values().any(|unit| {
                g.is_at_war(pid, unit.owner)
                    && g.rules.units[unit.kind].class == "military"
                    && g.wdist(city, unit.pos) <= PAUSED_WONDER_DANGER_RADIUS
                    && g.sees(&vision, unit.pos)
                    && g.unit_visible_to(unit.id, pid)
            })
            && !g
                .producible_items(pid, cid)
                .iter()
                .any(|item| matches!(item, Item::Project { .. }) && Self::space_race_item(g, item))
    }

    pub(super) fn see_host_saved_work(&self, g: &mut Game, pid: usize) {
        if !self.saved_work_is_seen || g.host_saved_work.is_empty() {
            return;
        }
        let saved = std::sync::Arc::clone(&g.host_saved_work);
        let mut seen = 0usize;
        for (cid, rows) in saved.iter() {
            let Some(city) = g.cities.get_mut(cid) else {
                continue;
            };
            if city.owner != pid {
                continue;
            }
            // The head's work is `City::production`; banking it again would
            // count it twice.
            let head = city.queue.first().map(Game::item_progress_key);
            for (key, progress) in rows {
                let wonder = wonder_of(key);
                if head.as_deref() == Some(key.as_str())
                    || (wonder.is_some() && head.as_deref().and_then(wonder_of) == wonder)
                    || !progress.is_finite()
                    || *progress <= 0.0
                {
                    continue;
                }
                // One wonder, one reading: a plot learned later must not add to
                // the work banked under the plot it replaces.
                if wonder.is_some() {
                    city.production_progress
                        .retain(|banked, _| banked == key || wonder_of(banked) != wonder);
                }
                let slot = city.production_progress.entry(key.clone()).or_insert(0.0);
                if *slot != *progress {
                    *slot = *progress;
                    seen += 1;
                }
            }
        }
        if seen > 0 && self.journal().wants(crate::reasoning::Level::Detail) {
            think!(self.journal(), Economy, Detail,
                "Saved work is seen on {} paused builds", seen;
                "the host keeps a switched item's progress; the resume path can now finish it");
        }
    }
}

#[cfg(test)]
mod tests;
