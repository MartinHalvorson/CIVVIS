//! `religion-finishes-majorities`: a Religion-target founder's offensive
//! spreaders work on living major civilizations that do not follow its faith.
//!
//! Religious victory asks for a majority of cities in every living major,
//! not every city in the world. The ordinary city score rewards population,
//! capital status and rival pressure, so it can send the corps to a city-state
//! or the remaining holdout city of an already converted civilization while
//! another major still needs conversion. This filter leaves that city's
//! charges for a civilization still needed by the victory condition.
//!
//! `GetReligionInMajorityOfCities` (shipped
//! `Base/Assets/UI/PartialScreens/WorldRankings.lua:2049`) is the host verdict;
//! it includes cities we have not located. Never infer a live rival's majority
//! from the visible subset if that verdict is missing. Native CIVVIS boards
//! use the complete city's strict-majority count. A reverted majority makes
//! the civilization eligible again on the next observed board.
//!
//! Home religious support is selected outside this offensive-only filter.
//! The gene is off by default and changes no other target or adopted faith.
//! A confirmed foreign majority one city above a tie can get one nearby
//! Missionary's charge before it falls, if native pressure rows show the loss
//! approaching. Otherwise a converted major continues to release the corps.
//!
//! ## thin-majority-keeps-the-corps
//!
//! A converted major releases the corps only once its majority stands more
//! than one city above half. Until then its cities that do not follow our
//! faith stay campaign targets, for the spreaders' target list, the wounded
//! spreader's spend and the pressure plan alike.
//!
//! **Why (live Civ 6, 2026-12-11..13: 28 Religious-target games, 19 won).**
//! Our faith took a rival major's majority 192 times and lost it again 106
//! times. Before every one of those 106 losses, our faith held at most half
//! the civilization's cities plus one, counting the cities we could see
//! (51 with every city seen, 55 with one to four unseen). Not one majority
//! with a wider margin was lost. Half of all the turns a rival major followed
//! us (1,846 of 3,613) stood at that margin, and on each of them version one
//! released the corps from that civilization's holdouts:
//! - Emperor civvis-t12-20261212T201353Z reached 5 of 6 majors at t200 and
//!   lost to a rival's Science at t205, having lost majorities at t144, t171,
//!   t187 and t204. From t150 its spreaders spent 937 unit-turns charting for
//!   a rival's unseen cities, while each city of Rome and Indonesia, whose
//!   majorities came and went, logged "needs no foreign spread" 1,200 to
//!   1,560 times.
//! - Deity civvis-t12-20261213T094432Z lost all five majorities it took (t154
//!   to t179) and lost to a rival's Science at t192.
//!
//! The fragile-majority reinforcement above stays as it is. It asks for every
//! city of the civilization to be seen, native pressure rows, a Missionary
//! within two tiles and exactly half plus one, which together held on few of
//! those turns.
//!
//! **The reading.** Our faith's cities are the rival's cities we know that
//! follow it; the civilization's size is the host's public city count, or
//! the cities we know where the host gives none. The majority is thin while
//! the first is at most half the second plus one. Unseen cities count against
//! the margin, so a civilization we cannot see well enough stays a target.
//! Off, nothing changes: version one's verdict is returned unread.

use super::*;

fn spread_city_at(g: &Game, pos: Pos) -> Option<u32> {
    g.city_at(pos)
        .or_else(|| g.nbrs(pos).into_iter().find_map(|p| g.city_at(p)))
}

struct FragileForeignSpread {
    city: u32,
    step: Option<Action>,
}

impl AdvancedAi {
    /// How soon a current native banner could lose its lead to another faith
    /// under the two reported passive rates. This is not a forecast of rival
    /// actions, and invalid or missing rows cannot authorize a charge.
    fn native_majority_city_runway(g: &Game, cid: u32, faith: &str) -> Option<f64> {
        let rows = g.observed_city_faiths.get(&cid)?;
        let own = rows.iter().find(|r| r.religion.as_deref() == Some(faith))?;
        if !own.pressure.is_finite() || !own.per_turn.is_finite() || own.pressure <= 0.0 {
            return None;
        }
        rows.iter()
            .filter(|r| {
                r.religion.as_deref().is_some_and(|f| f != faith)
                    && r.pressure.is_finite()
                    && r.pressure > 0.0
                    && r.per_turn.is_finite()
                    && r.per_turn > own.per_turn
            })
            .map(|r| ((own.pressure - r.pressure) / (r.per_turn - own.per_turn)).max(0.0))
            .min_by(f64::total_cmp)
    }

    /// Keep a just-won native majority when an exact target is in range from
    /// here or after one legal move. Home defense and ordinary religious
    /// safety have already had first call on the Missionary.
    fn plan_fragile_foreign_majority(
        &self,
        g: &Game,
        pid: usize,
        uid: u32,
        faith: &str,
    ) -> Option<FragileForeignSpread> {
        const PRESSURE_HORIZON: f64 = 8.0;
        if !self.religion_finishes_majorities
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || !g.victory_conditions.religious
            || g.host_observed.is_empty()
            || g.players[pid].religion.as_deref() != Some(faith)
            || g.majority_religion_of(pid) != Some(faith)
        {
            return None;
        }
        let unit = g.units.get(&uid)?;
        if unit.owner != pid
            || unit.kind != "missionary"
            || unit.religion.as_deref() != Some(faith)
            || unit.charges <= 0
            || unit.moves_left <= 0.0
        {
            return None;
        }
        let start = unit.pos;
        let mut choices: Vec<_> = g
            .wdisk(start, 2)
            .into_iter()
            .filter_map(|pos| {
                let cid = g.city_at(pos)?;
                let city = &g.cities[&cid];
                let owner = city.owner;
                if owner == pid
                    || g.same_team(pid, owner)
                    || g.is_at_war(pid, owner)
                    || g.city_religion(city) != Some(faith)
                    || g.observed_majority_religion.get(&owner).map(String::as_str) != Some(faith)
                    || !g.host_observed.contains(&pos)
                {
                    return None;
                }
                let runway = Self::native_majority_city_runway(g, cid, faith)?;
                if runway > PRESSURE_HORIZON {
                    return None;
                }
                let cities = g.player_city_ids(owner);
                let count = g.observed_public_empire_stats.get(&owner)?.city_count?;
                if count < 2
                    || cities.len() != count
                    || !cities
                        .iter()
                        .all(|id| g.observed_city_religion_markers.contains(id))
                    || cities
                        .iter()
                        .filter(|id| g.city_religion(&g.cities[*id]) == Some(faith))
                        .count()
                        != count / 2 + 1
                {
                    return None;
                }
                Some((runway, cid))
            })
            .collect();
        if choices.is_empty() {
            return None;
        }
        choices.sort_by_shared(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let threats = self.religious_field_threats(g, pid, uid);
        let theological = self.theological_threats(g, pid, uid);
        let spread = Action::Spread { unit: uid };
        for (_, cid) in choices {
            // A native plan cannot advance the observed banner after a
            // hypothetical spread. Don't reserve a second charge to the same
            // city on that stale reading, including an already-consumed unit.
            if g.log
                .since(g.log.len().saturating_sub(128))
                .rev()
                .take_while(|(_, action)| !matches!(action, Action::EndTurn))
                .any(|(owner, action)| {
                    *owner == pid
                        && matches!(action, Action::Spread { unit } if
                        g.units.get(unit).is_none_or(|u| spread_city_at(g, u.pos) == Some(cid)))
                })
            {
                continue;
            }
            for pos in std::iter::once(start).chain(g.nbrs(start)) {
                if spread_city_at(g, pos) != Some(cid)
                    || !g.host_observed.contains(&pos)
                    || Self::religious_tile_in_reach(g, pid, pos, &threats)
                    || Self::theological_threats_reaching(g, uid, pos, &theological) > 0
                {
                    continue;
                }
                let step = (pos != start).then_some(Action::Move { unit: uid, to: pos });
                let mut probe = g.speculative_clone();
                if step.as_ref().is_some_and(|a| probe.apply(pid, a).is_err())
                    || probe.apply(pid, &spread).is_err()
                {
                    continue;
                }
                return Some(FragileForeignSpread { city: cid, step });
            }
        }
        None
    }

    fn apply_fragile_foreign_majority(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        faith: &str,
        plan: FragileForeignSpread,
    ) -> bool {
        if plan
            .step
            .as_ref()
            .is_some_and(|action| g.apply(pid, action).is_err())
        {
            return false;
        }
        if g.apply(pid, &Action::Spread { unit: uid }).is_ok() {
            think!(self.journal(), Faith, Decision,
                "{} Missionary shores up {}", faith, g.cities[&plan.city].name;
                "religion-finishes-majorities: the host shows a one-city majority and this banner's lead is shrinking, so reinforce once before traveling on");
            return true;
        }
        plan.step.is_some()
    }

    pub(super) fn reinforce_fragile_foreign_majority(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        faith: &str,
    ) -> bool {
        let Some(plan) = self.plan_fragile_foreign_majority(g, pid, uid, faith) else {
            return false;
        };
        self.apply_fragile_foreign_majority(g, pid, uid, faith, plan)
    }

    /// In Arabia's Cumae capture, the Missionary's last-charge scout order
    /// returned before the normal spread phase. Only a concrete safe native
    /// reinforcement may interrupt that scouting instruction. Let the
    /// home guard and ordinary first aid keep their room even in that case.
    pub(super) fn reinforce_fragile_majority_before_scout(
        &self,
        g: &mut Game,
        pid: usize,
        uid: u32,
    ) -> Option<bool> {
        if !self.religion_finishes_majorities
            || g.host_observed.is_empty()
            || g.units
                .get(&uid)
                .is_none_or(|u| u.kind != "missionary" || u.charges != 1)
            || !self.keeps_its_last_charge(g, pid, uid)
        {
            return None;
        }
        let faith = g.players[pid].religion.clone()?;
        let order = self.plan_fragile_foreign_majority(g, pid, uid, &faith)?;
        if let Some(acted) = self.holy_city_guard_step(g, pid, uid, &faith) {
            return Some(acted);
        }
        self.apply_fragile_foreign_majority(g, pid, uid, &faith, order)
            .then_some(true)
    }

    pub(super) fn religion_campaign_needs_city(
        &self,
        g: &Game,
        pid: usize,
        city: &crate::game::City,
        religion: &str,
    ) -> bool {
        if !self.religion_finishes_majorities
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || g.players[pid].religion.as_deref() != Some(religion)
            || city.owner == pid
        {
            return true;
        }
        let owner = &g.players[city.owner];
        if !owner.alive || !owner.is_major() {
            return false;
        }
        let converted = Self::religion_campaign_has_converted_civ(g, city.owner, religion);
        // Every spreader asks this of every city.
        let about = ("needs no foreign spread", city.id, city.owner, religion);
        let detail = crate::reasoning::Level::Detail;
        if converted && self.journal().wants_first(detail, about) {
            think!(self.journal(), Faith, Detail,
                "{} needs no foreign spread", city.name;
                "religion-finishes-majorities: civilization {} already follows {}",
                city.owner, religion);
        }
        !converted
    }

    /// Whether the corps leaves `owner` alone: it follows `religion`
    /// (`religion-finishes-majorities`) and, under
    /// `thin-majority-keeps-the-corps`, by more than half plus one. With that
    /// gene off this is version one's verdict.
    pub(super) fn religion_campaign_releases_civ(
        &self,
        g: &Game,
        owner: usize,
        religion: &str,
    ) -> bool {
        Self::religion_campaign_has_converted_civ(g, owner, religion)
    }

    /// Rivals whose Inquisitors keep taking our pressure, while another is left to convert.
    pub(super) fn exp_rivals_that_wait(&self, g: &Game, pid: usize, religion: &str) -> Vec<usize> {
        let Some(allowed) = g.exp_cleansings_allowed(pid) else {
            return Vec::new();
        };
        let (late, others): (Vec<usize>, Vec<usize>) = g
            .players
            .iter()
            .filter(|rival| {
                rival.id != pid
                    && rival.alive
                    && rival.is_major()
                    && !g.same_team(pid, rival.id)
                    && !self.religion_campaign_releases_civ(g, rival.id, religion)
            })
            .map(|rival| rival.id)
            .partition(|rival| {
                let taken = g.players[pid].counters.get(&format!("exp_cleansed:{rival}"));
                taken.is_some_and(|times| *times >= allowed)
            });
        if others.is_empty() {
            Vec::new()
        } else {
            late
        }
    }

    /// Whether an offensive spreader on a Religion seat may target a foreign
    /// city owned by `owner`.
    ///
    /// Peaceful rivals are always allowed. Once `corps-comes-home-alive` (so
    /// `condemners_near` keeps spreaders outside every visible enemy soldier's
    /// and warship's reach) and `religion-finishes-majorities` are both armed
    /// on a Religion-target founder, an at-war living major rival also becomes
    /// eligible whenever no peaceful living major rival still has a known
    /// unconverted city that the campaign needs. This keeps peaceful fronts
    /// first while preventing a stubborn wartime holdout from freezing the
    /// Apostle corps indefinitely.
    pub(super) fn religion_target_war_allowed(
        &self,
        g: &Game,
        pid: usize,
        owner: usize,
        religion: &str,
    ) -> bool {
        self.religion_targets(g, pid, religion)(owner)
    }

    /// [`Self::religion_target_war_allowed`] for a caller that asks it of city after city.
    /// Whether the wars are open to the corps is the same for every owner, and takes a look
    /// at every city there is. Each owner is judged once.
    pub(super) fn religion_targets<'a>(
        &'a self,
        g: &'a Game,
        pid: usize,
        religion: &'a str,
    ) -> impl Fn(usize) -> bool + 'a {
        let wars_are_open = std::cell::OnceCell::new();
        let allowed = move |owner: usize| {
            if !g.is_at_war(pid, owner) {
                return true;
            }
            let target = &g.players[owner];
            target.alive
                && target.is_major()
                && !g.same_team(pid, owner)
                && *wars_are_open.get_or_init(|| self.religion_wars_are_open(g, pid, religion))
        };
        // A bit for each owner that was asked about, and one for each that is allowed.
        let (asked, open) = (std::cell::Cell::new(0u64), std::cell::Cell::new(0u64));
        move |owner| {
            let Some(bit) = 1u64.checked_shl(owner as u32) else {
                return allowed(owner);
            };
            if asked.get() & bit == 0 {
                asked.set(asked.get() | bit);
                if allowed(owner) {
                    open.set(open.get() | bit);
                }
            }
            open.get() & bit != 0
        }
    }

    /// Whether the corps may turn to the rivals it is at war with: no peaceful one is left
    /// to convert.
    fn religion_wars_are_open(&self, g: &Game, pid: usize, religion: &str) -> bool {
        if !self.corps_comes_home_alive
            || !self.religion_finishes_majorities
            || self.active_victory_target(g) != Some(VictoryTarget::Religion)
            || !g.victory_conditions.religious
            || g.players[pid].religion.as_deref() != Some(religion)
        {
            return false;
        }
        !g.cities.values().any(|city| {
            let rival = &g.players[city.owner];
            city.owner != pid
                && !g.is_at_war(pid, city.owner)
                && !g.same_team(pid, city.owner)
                && rival.alive
                && rival.is_major()
                && g.city_religion(city) != Some(religion)
                && !self.religion_campaign_releases_civ(g, city.owner, religion)
        })
    }

    /// Whether a visible hostile non-air military unit sits within two tiles
    /// of `city_pos` (used to prefer unguarded at-war cities over garrisoned
    /// ones so spreaders convert open flanks first).
    pub(super) fn city_guarded_by_war_enemy(&self, g: &Game, pid: usize, city_pos: Pos) -> bool {
        g.units.values().any(|soldier| {
            soldier.owner != pid
                && Some(soldier.owner) != g.barb_pid
                && soldier.hp > 0
                && g.is_at_war(pid, soldier.owner)
                && g.wdist(city_pos, soldier.pos) <= 2
                && self.battlefront_unit_visible(g, pid, soldier.id)
                && {
                    let spec = &g.rules.units[soldier.kind];
                    spec.class == "military" && spec.domain.as_deref() != Some("air")
                }
        })
    }

    /// Never let the visible subset stand in for a missing native verdict.
    pub(super) fn religion_campaign_has_converted_civ(
        g: &Game,
        owner: usize,
        religion: &str,
    ) -> bool {
        match g.observed_majority_religion.get(&owner) {
            Some(faith) => faith == religion,
            None if g.knows_only_the_public_record_of(owner) => false,
            None => g.civ_follows_religion(owner, religion),
        }
    }
}

#[cfg(test)]
mod tests;
