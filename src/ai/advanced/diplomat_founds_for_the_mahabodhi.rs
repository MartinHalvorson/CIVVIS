//! `diplomat-founds-for-the-mahabodhi`: a seat assigned Diplomacy plays the
//! Religion lane's opening until the Mahabodhi Temple is settled, then plays
//! Diplomacy for the rest of the game.
//!
//! **Why.** The Mahabodhi Temple is two of the twenty Diplomatic Victory
//! points and only the founder of a religion may build it. The Religion
//! lane's opening founds one; the Diplomatic lane's does not, although
//! `diplo-seat-wonder-claim` lets it into the Prophet race
//! (`AdvancedAi::diplomat_needs_a_religion`): the race admits only the best
//! contenders, and a Deity rival is always further along.
//!
//! **What it does.** In a lobby Diplomacy settles
//! (`BasicAi::diplomacy_settles_the_game`) with the Religious victory open,
//! the seat takes the Religion target on its first turn and keeps it while
//! all of these hold:
//!
//! - a religion can still be ours (`AdvancedAi::religion_race_lost` is false);
//! - nobody has built the Mahabodhi Temple;
//! - the turn is at most [`LOAN_LAST_TURN`].
//!
//! When one fails it takes Diplomacy back, for good. The test reads only the
//! board, so a seat rebuilt every turn (the live game's) decides the same way
//! as one that remembers.
//!
//! Off, on any other target, or in a lobby without both victories, nothing
//! changes.

use super::diplo_wonder_claim::MAHABODHI_TEMPLE;
use super::*;

/// The last turn the seat keeps the Religion target. In live Deity games of
/// 2026-12-08..26 a seat finished the Mahabodhi Temple on turns 68 to 122,
/// eleven of thirteen by turn 101.
pub(super) const LOAN_LAST_TURN: u32 = 110;

impl AdvancedAi {
    /// Whether a seat assigned Diplomacy should hold the Religion target
    /// this turn. See the module.
    fn founding_still_pays(g: &Game, pid: usize) -> bool {
        g.difficulty == "deity"
            && BasicAi::diplomacy_settles_the_game(g)
            && g.victory_conditions.religious
            && g.turn <= LOAN_LAST_TURN
            && !Self::religion_race_lost(g, pid)
            && !g.wonder_built(MAHABODHI_TEMPLE)
            // EXPERIMENT ONLY: `CIVVIS_EXP_SEEN=1` also asks the list the view
            // fills for a wonder standing in a city the seat has never seen.
            && !(std::env::var("CIVVIS_EXP_SEEN").is_ok()
                && g.host_unavailable_wonders
                    .contains(&crate::name!("mahabodhi_temple")))
    }

    /// See the module. Runs once a turn, before the turn reads its target and
    /// before `religion-lane-hands-over`, which would give a lost race to
    /// Science.
    pub(super) fn diplomat_founds_first(&mut self, g: &Game, pid: usize) {
        if !self.diplomat_founds_for_the_mahabodhi {
            return;
        }
        // LEAN FORM under test: the loan ends the turn the religion is ours.
        // Levels 1 and 2 end the loan at the founding; 3 keeps the whole loan
        // and adds the errand below to it.
        let lean = matches!(Self::lean_level(), 1 | 2);
        let pays = Self::founding_still_pays(g, pid)
            && !(lean && g.players[pid].religion.is_some());
        // EXPERIMENT ONLY: why the Temple is or is not offered.
        if std::env::var("CIVVIS_EXP_DIAG").is_ok()
            && g.turn >= 40
            && g.turn % 5 == 0
            && g.players[pid].religion.is_some()
            && !g.wonder_built(MAHABODHI_TEMPLE)
        {
            let cities = g.player_city_ids(pid);
            let per_city: Vec<String> = cities
                .iter()
                .map(|cid| {
                    let city = &g.cities[cid];
                    format!(
                        "{}:hs={} temple={} ground={} sites={} prod={:.0}",
                        city.name,
                        city.districts.contains_key(crate::name!("holy_site")) as u8,
                        g.city_has_whole_building(city, crate::name!("temple")) as u8,
                        g.wonder_ground_ignoring_prereqs(*cid, MAHABODHI_TEMPLE).len(),
                        g.wonder_sites(*cid, MAHABODHI_TEMPLE).len(),
                        g.city_yields(*cid).production
                    )
                })
                .collect();
            think!(self.journal(), Strategy, Strategy,
                   "DIAG mahabodhi";
                   "turn {} theology={} target={:?} loan={} | {}",
                   g.turn,
                   g.players[pid].civics.contains(&crate::name!("theology")),
                   self.victory_target, self.founding_for.is_some(),
                   per_city.join(" ; "));
        }
        if let Some(lane) = self.founding_for {
            if self.victory_target != Some(VictoryTarget::Religion) {
                // Another rule moved the seat. The loan is over.
                self.founding_for = None;
                self.loan_returned = true;
            } else if !pays {
                self.founding_for = None;
                self.loan_returned = true;
                think!(self.journal(), Strategy, Strategy,
                       "Taking the {} lane back", lane.as_str();
                       "diplomat-founds-for-the-mahabodhi: turn {}, religion ours={}, {} of {} founded, Mahabodhi Temple built={}",
                       g.turn, g.players[pid].religion.is_some(), g.religions_founded(),
                       g.max_religions(), g.wonder_built(MAHABODHI_TEMPLE));
                self.retarget(lane);
            }
            return;
        }
        // WIDENED FORM under test: the tag on a seat of any lane but Religion.
        // While the founding pays the seat holds Religion; after it, Diplomacy,
        // whatever lane it was dealt. `CIVVIS_EXP_FOUND_LANES=all` keeps the
        // older experiment (the loan gives the dealt lane back).
        let any_lane = std::env::var("CIVVIS_EXP_FOUND_LANES").is_ok_and(|v| v == "all");
        let widened = std::env::var("CIVVIS_EXP_FOUND_LANES").is_ok_and(|v| v == "diplomacy");
        if self.loan_returned || self.lane_lost {
            return;
        }
        let dealt = self.victory_target;
        if dealt == Some(VictoryTarget::Religion) {
            return;
        }
        let lobby = g.difficulty == "deity"
            && BasicAi::diplomacy_settles_the_game(g)
            && g.victory_conditions.religious;
        if !lobby {
            return;
        }
        let eligible = dealt == Some(VictoryTarget::Diplomacy) || any_lane || widened;
        if !eligible {
            return;
        }
        if pays {
            self.founding_for = Some(if widened {
                VictoryTarget::Diplomacy
            } else {
                dealt.unwrap_or(VictoryTarget::Diplomacy)
            });
            think!(self.journal(), Strategy, Strategy,
                   "Playing the Religion opening for the Mahabodhi Temple";
                   "diplomat-founds-for-the-mahabodhi: turn {}; two of the twenty points, and only a founder may build it",
                   g.turn);
            self.retarget(VictoryTarget::Religion);
        } else if widened && dealt != Some(VictoryTarget::Diplomacy) {
            self.loan_returned = true;
            think!(self.journal(), Strategy, Strategy,
                   "Playing for Diplomacy";
                   "diplomat-founds-for-the-mahabodhi: turn {}; Diplomacy settles this lobby",
                   g.turn);
            self.retarget(VictoryTarget::Diplomacy);
        }
    }
}

impl AdvancedAi {
    /// LEAN FORM under test: whether a founder on the Diplomacy target still
    /// owes itself the Mahabodhi Temple's Temple and civic.
    pub(super) fn mahabodhi_errand_active(&self, g: &Game, pid: usize) -> bool {
        self.diplomat_founds_for_the_mahabodhi
            && matches!(Self::lean_level(), 1..=3)
            && g.difficulty == "deity"
            && BasicAi::diplomacy_settles_the_game(g)
            && g.players[pid].religion.is_some()
            && !g.wonder_built(MAHABODHI_TEMPLE)
            && g.turn <= 130
            && !self.lane_lost
            && (self.active_victory_target(g) == Some(VictoryTarget::Diplomacy)
                || (Self::lean_level() == 3 && self.founding_for.is_some()))
    }

    /// EXPERIMENT: 0 off, 1 the lean loan, 2 also sites and buys the Woods.
    pub(super) fn lean_level() -> u8 {
        std::env::var("CIVVIS_EXP_LEAN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    /// The Woods beside `pos` the Mahabodhi Temple could stand on for `cid`:
    /// within three tiles of the centre, bare of districts, wonders and
    /// resources, ours (`owned`) or nobody's.
    pub(super) fn mahabodhi_woods_beside(g: &Game, cid: u32, pos: Pos, owned: bool) -> Vec<Pos> {
        let city = &g.cities[&cid];
        let forest = crate::name!("forest");
        g.nbrs(pos)
            .into_iter()
            .filter(|woods| {
                *woods != city.pos
                    && g.wdist(*woods, city.pos) <= 3
                    && g.map.tiles.get(woods).is_some_and(|tile| {
                        tile.feature == Some(forest)
                            && tile.district.is_none()
                            && tile.district_foundation.is_none()
                            && tile.wonder.is_none()
                            && tile.wonder_foundation.is_none()
                            && tile.resource.is_none()
                            && if owned {
                                tile.owner_city == Some(cid)
                            } else {
                                tile.owner_city.is_none()
                            }
                    })
            })
            .collect()
    }

    /// Where `cid`'s Holy Site stands, finished or founded.
    fn holy_site_pos(g: &Game, cid: u32) -> Option<Pos> {
        let city = &g.cities[&cid];
        city.owned_tiles.iter().copied().find(|pos| {
            g.map.tiles.get(pos).is_some_and(|tile| {
                tile.district
                    .is_some_and(|district| g.district_family(district) == "holy_site")
                    || tile
                        .district_foundation
                        .as_ref()
                        .is_some_and(|f| g.district_family(f.district) == "holy_site")
            })
        })
    }

    /// The founding Holy Site moved beside Woods when its city has such a
    /// site. `item` comes back unchanged otherwise.
    pub(super) fn holy_site_beside_woods(&self, g: &Game, cid: u32, item: Item) -> Item {
        if !self.diplomat_founds_for_the_mahabodhi || Self::lean_level() < 2 {
            return item;
        }
        let Item::District { district, pos } = &item else {
            return item;
        };
        let woods = |pos: Pos| {
            Self::mahabodhi_woods_beside(g, cid, pos, true).len() * 2
                + Self::mahabodhi_woods_beside(g, cid, pos, false).len()
        };
        if woods(*pos) > 0 {
            return item;
        }
        g.district_sites(cid, *district)
            .into_iter()
            .filter(|site| woods(*site) > 0)
            .max_by(|a, b| {
                woods(*a)
                    .cmp(&woods(*b))
                    .then(
                        g.district_yields(*district, *a)
                            .faith
                            .total_cmp(&g.district_yields(*district, *b).faith),
                    )
                    .then(b.cmp(a))
            })
            .map_or(item.clone(), |site| Item::District {
                district: *district,
                pos: site,
            })
    }

    /// No Holy Site of ours has Woods beside it: buy the Woods beside one, or
    /// found a Holy Site beside Woods in the strongest city without one.
    fn mahabodhi_makes_its_ground(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if Self::lean_level() < 2 {
            return;
        }
        let cities = g.player_city_ids(pid);
        // A plot first: the Holy Site stands, the Woods is nobody's.
        let mut plot: Option<(u32, Pos, f64)> = None;
        for cid in &cities {
            let Some(site) = Self::holy_site_pos(g, *cid) else {
                continue;
            };
            for woods in Self::mahabodhi_woods_beside(g, *cid, site, false) {
                if let Some(cost) = g.plot_purchase_cost(pid, *cid, woods) {
                    if plot.is_none_or(|(_, _, least)| cost < least) {
                        plot = Some((*cid, woods, cost));
                    }
                }
            }
        }
        if let Some((city, pos, cost)) = plot {
            if g.players[pid].gold >= cost
                && g.apply(pid, &Action::BuyPlot { city, pos, cost }).is_ok()
            {
                think!(self.journal(), Economy, Decision,
                    "{} buys the Woods beside its Holy Site", g.cities[&city].name;
                    "diplomat-founds-for-the-mahabodhi: {cost:.0} Gold; the Mahabodhi Temple stands on Woods beside a Holy Site");
            }
            return;
        }
        // Else a Holy Site beside Woods.
        let mut best: Option<(u32, Item, f64)> = None;
        for cid in &cities {
            let city = &g.cities[cid];
            if Self::holy_site_pos(g, *cid).is_some()
                || plan.threatened_city == Some(*cid)
                || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                || matches!(city.queue.first(), Some(Item::Unit { .. }))
            {
                continue;
            }
            let production = g.city_yields(*cid).production;
            if best.as_ref().is_some_and(|(_, _, most)| production <= *most) {
                continue;
            }
            let districts: Vec<Name> = g
                .rules
                .districts
                .iter()
                .map(|(name, _)| *name)
                .filter(|district| g.district_family(*district) == "holy_site")
                .collect();
            for district in districts {
                let site = g
                    .district_sites(*cid, district)
                    .into_iter()
                    .filter(|site| !Self::mahabodhi_woods_beside(g, *cid, *site, true).is_empty())
                    .max_by(|a, b| {
                        g.district_yields(district, *a)
                            .faith
                            .total_cmp(&g.district_yields(district, *b).faith)
                            .then(b.cmp(a))
                    });
                if let Some(pos) = site {
                    let item = Item::District { district, pos };
                    if g.can_produce(pid, *cid, &item) {
                        best = Some((*cid, item, production));
                    }
                }
            }
        }
        if let Some((cid, item, _)) = best {
            if g.apply(pid, &Action::Produce { city: cid, item }).is_ok() {
                think!(self.journal(), Faith, Decision,
                    "{} founds a Holy Site beside Woods", g.cities[&cid].name;
                    "diplomat-founds-for-the-mahabodhi: no Holy Site of ours has Woods beside it");
            }
        }
    }

    /// Theology, the civic of the Temple and of the wonder.
    pub(super) fn mahabodhi_civic_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        // Level 4: Theology is the civic goal from the first turn of the
        // loan, not from the founding. Nothing else changes.
        let early = Self::lean_level() == 4
            && self.diplomat_founds_for_the_mahabodhi
            && self.founding_for.is_some()
            && !g.wonder_built(MAHABODHI_TEMPLE);
        ((self.mahabodhi_errand_active(g, pid) || early)
            && !g.players[pid].civics.contains(&crate::name!("theology")))
        .then_some("theology")
    }

    /// One Shrine and one Temple, in the city whose Holy Site has Woods
    /// beside it: bought with Faith when the bank covers it, else put at the
    /// head of the queue. One claim a turn.
    pub(super) fn mahabodhi_temple_errand(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.mahabodhi_errand_active(g, pid) || self.base.book_pos < 4 {
            return;
        }
        let holy = crate::name!("holy_site");
        let mut best: Option<(u32, f64)> = None;
        for cid in g.player_city_ids(pid) {
            let city = &g.cities[&cid];
            if !g.city_has_district_family(city, holy)
                || g.wonder_ground_ignoring_prereqs(cid, MAHABODHI_TEMPLE).is_empty()
            {
                continue;
            }
            if Self::city_holds_family(g, city, "temple") {
                // Ground and a Temple: the wonder claim takes it from here.
                return;
            }
            let production = g.city_yields(cid).production;
            if best.is_none_or(|(_, most)| production > most) {
                best = Some((cid, production));
            }
        }
        let Some((cid, _)) = best else {
            self.mahabodhi_makes_its_ground(g, pid, plan);
            return;
        };
        let city = &g.cities[&cid];
        if plan.threatened_city == Some(cid)
            || (city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
        {
            return;
        }
        for family in ["shrine", "temple"] {
            if Self::city_holds_family(g, &g.cities[&cid], family) {
                continue;
            }
            let Some(Item::Building { building }) = BasicAi::civ_building(g, pid, cid, family)
            else {
                return;
            };
            if g.building_faith_purchase_cost(pid, cid, building.as_str())
                .is_some_and(|cost| g.players[pid].faith + f64::EPSILON >= cost)
                && g.apply(
                    pid,
                    &Action::BuyBuilding {
                        city: cid,
                        building,
                        currency: "faith".to_string(),
                    },
                )
                .is_ok()
            {
                think!(self.journal(), Faith, Decision,
                    "{} buys its {} for the Mahabodhi Temple", g.cities[&cid].name, building;
                    "diplomat-founds-for-the-mahabodhi: the one Temple the wonder needs");
                return;
            }
            let may_displace = match g.cities[&cid].queue.first() {
                None => true,
                Some(Item::District { .. } | Item::Project { .. }) => true,
                Some(Item::Building { building: head }) => {
                    let head_family = g
                        .rules
                        .buildings
                        .get(head)
                        .and_then(|spec| spec.replaces)
                        .unwrap_or(*head);
                    !matches!(head_family.as_str(), "shrine" | "temple") && !g.rules.is_wall(*head)
                }
                _ => false,
            };
            if may_displace
                && g.apply(
                    pid,
                    &Action::Produce {
                        city: cid,
                        item: Item::Building { building },
                    },
                )
                .is_ok()
            {
                think!(self.journal(), Faith, Decision,
                    "{} starts its {} for the Mahabodhi Temple", g.cities[&cid].name, building;
                    "diplomat-founds-for-the-mahabodhi: the one Temple the wonder needs");
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests;
