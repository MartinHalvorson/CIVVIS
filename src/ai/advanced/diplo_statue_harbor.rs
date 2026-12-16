//! `diplo-seat-statue-harbor`: on a seat aiming at a Diplomatic victory, the
//! strongest coastal city builds its Harbor once Celestial Navigation allows
//! it, so the Statue of Liberty (+4 Diplomatic Victory Points) is producible
//! the turn Civil Engineering lands.
//!
//! **Why (live Emperor Pericles, 2026-10-30).**
//! - The diplomatic racer stalls short of twenty: civvis-20261030T111154Z sat
//!   at 18 points from t183 to its t213 loss, every rival voting B on our
//!   claim, so the last points had to come from outside the Congress. The
//!   Statue of Liberty is the largest such source, four points.
//! - The Statue must stand on a coast tile next to a Harbor
//!   (`wonders.json`: `adjacent_district: harbor`). In 101932Z it was never
//!   once on our buildable list: our only Harbor stood in a 15-19 Production
//!   city, from t160. `diplo-seat-wonder-claim` can only claim what the menu
//!   offers.
//!
//! **What the gene does.** For a Diplomacy seat that has not seen the Statue
//! built or ruled out by the host, when no city of ours with at least
//! [`STATUE_HARBOR_PRODUCTION_SHARE`] of the best candidate's Production holds
//! or queues a Harbor that leaves the Statue a site, the unthreatened city with
//! the most Production that can build its first Harbor in time on such a site
//! ([`AdvancedAi::statue_room`]) claims it:
//! an idle queue, or one over a deferrable head that keeps its progress (the
//! Theater claim's rule), with the other claims' heads kept. The delegated
//! governor's rescoring leaves it alone ([`AdvancedAi::statue_harbor_holds`]).
//!
//! **`diplo-seat-statue-civic-first`** (2026-11-13, live Deity Rome, 6-player
//! Continents, Online). The Harbor is there "the turn Civil Engineering
//! lands", and the civic lands late. Civil Engineering needs Mercantilism and
//! nothing else; `civvis-20261113T195128Z` held Mercantilism at t82 and Civil
//! Engineering at t118, `204218Z` at t93 and t134. In between the civic slot
//! took Diplomatic Service, The Enlightenment, Nationalism, Colonialism,
//! Natural History and Scorched Earth, each "the most valuable step toward
//! class struggle" (`government-ladder-2`): `civic_value` prices Civil
//! Engineering without its wonder, so it came last of the seven. It is 920
//! Culture (460 at Online), about twelve turns at the seat's 35-40 a turn.
//! The Statue then stood at t152 and t166, and the day's five Diplomatic seats
//! ended on 11, 16, 17, 19 and 16 of the twenty points, each game lost to a
//! rival's Science victory at t182-199.
//!
//! So while the active target is Diplomacy and the lane is not lost, the
//! Statue is still open, the seat holds a tier-two government's civic (Divine
//! Right, Exploration or Reformed Church: the ladder's first rung is not
//! delayed) and a city of ours holds or queues a Harbor that leaves the Statue
//! a site, the civic goal is Civil Engineering until it is adopted
//! ([`AdvancedAi::diplo_statue_civic_goal`]): ahead of the government ladder,
//! behind the emergency and window goals. The steps toward it (Feudalism,
//! Guilds, Medieval Faires, Humanism, Mercantilism) are the ladder's own road
//! in the same order, so only what follows Mercantilism moves. Grep the
//! journal for `toward civil engineering`. Off, nothing changes.
//!
//! **`statue-civic-beside-the-harbor`** (2026-12-11, live Deity, 6-player,
//! Diplomatic victory on). The civic goal above waits for the Harbor to stand
//! or be queued, so Harbor, civic and wonder run one after another. On the
//! day's nine played-out Deity/Emperor seats, all five wins completed the
//! Statue (t157-174), each time the last step to twenty points. None of the
//! four losses did, and each lost a rival's Science victory 1-3 points
//! short. Their Congress points before the Statue matched the wins' (14-17 by
//! t152 against 15-17). `civvis-t11-20261211T050856Z`, `053931Z` and
//! `060828Z` never adopted Civil Engineering: their first Harbor came at t165,
//! t169 or never. In the wins a Harbor had stood since t74-108 by accident,
//! Civil Engineering followed at t129-146, and the Statue was buildable the
//! turn it landed.
//!
//! Under the gene a Diplomatic seat names Civil Engineering as soon as a city
//! of ours *can* build the Statue's Harbor within [`STATUE_HARBOR_MAX_TURNS`]
//! (`statue_harbor_site`), not only once one stands or is queued, so the
//! civic runs beside the Harbor instead of after it. Every other condition of
//! the goal is unchanged: a Diplomacy seat, the lane not lost, a tier-two
//! government civic, the Statue still open. The gene does not build the
//! Harbor itself (`diplo-seat-statue-harbor` does). Off, the goal is exactly
//! the one above.
//!
//! **`science-seat-builds-the-statue`** (2026-11-06): a seat aiming at Science
//! does the same from [`SCIENCE_STATUE_HARBOR_TURN`]. Deity 11-05, 51 games: the
//! Statue was on the buildable list in 20, mostly for want of a Harbor by the
//! site. An earlier Harbor would stand in the way of the first Campus.
//!
//! Off, or for a seat not aiming at Diplomacy, nothing changes.

use super::*;

/// A Harbor in a city with at least this share of the best candidate's
/// Production already serves the Statue.
pub(super) const STATUE_HARBOR_PRODUCTION_SHARE: f64 = 0.75;

/// Build turns past which a city does not start the Statue's Harbor: the
/// first-district horizon (`FIRST_CAMPUS_MAX_TURNS`).
pub(super) const STATUE_HARBOR_MAX_TURNS: f64 = 15.0;

/// The first turn a Science seat starts the Statue's Harbor. Civil Engineering
/// landed at a median t152 (t140-159) across 51 Deity Online games, and the
/// Harbor needs up to [`STATUE_HARBOR_MAX_TURNS`] of that lead.
pub(super) const SCIENCE_STATUE_HARBOR_TURN: u32 = 120;

impl AdvancedAi {
    /// Whether this seat reaches for the Statue this turn: a Diplomacy seat,
    /// or under `science-seat-builds-the-statue` a Science seat from
    /// [`SCIENCE_STATUE_HARBOR_TURN`].
    pub(super) fn statue_harbor_seat(&self, g: &Game) -> bool {
        if !g.victory_conditions.diplomatic {
            return false;
        }
        // `diplo-seat-statue-harbor-2`: every racing lane in a game with
        // Diplomatic Victory on, from its own turn. False with it off.
        let every_lane = self.every_lane_reaches_for_the_statue(g);
        match self.active_victory_target(g) {
            Some(VictoryTarget::Diplomacy) => true,
            Some(VictoryTarget::Science) => {
                (self.science_seat_builds_the_statue && g.turn >= SCIENCE_STATUE_HARBOR_TURN)
                    || every_lane
            }
            Some(VictoryTarget::Culture | VictoryTarget::Religion) => {
                (self.culture_and_religion_build_the_statue && g.turn >= SCIENCE_STATUE_HARBOR_TURN)
                    || every_lane
            }
            _ => false,
        }
    }

    /// Whether the Statue of Liberty is still open to this seat: no city on
    /// the board holds it and the host has not ruled it out.
    pub(super) fn statue_still_open(g: &Game) -> bool {
        let statue = crate::name!("statue_of_liberty");
        g.rules.wonders.contains_key(&statue)
            && !g.host_unavailable_wonders.contains(&statue)
            && !g
                .cities
                .values()
                .any(|city| city.wonders.contains_key(&statue))
    }

    /// `diplo-seat-statue-civic-first`: Civil Engineering as the civic goal
    /// of a Diplomatic seat whose Statue of Liberty is still open, whose
    /// first tier-two government civic is in hand and one of whose cities
    /// holds or queues the Statue's Harbor. `None` with the gene off, on
    /// another target, on a lost lane, and once the civic is adopted. See
    /// the module.
    ///
    /// `statue-civic-beside-the-harbor`: on a Diplomatic seat, a city of ours
    /// that can build the Statue's Harbor in time (`statue_harbor_site`)
    /// stands in for one that holds or queues it, so the civic runs beside
    /// the Harbor. See the module.
    ///
    /// `racer-seat-statue-civic-first` (operator tournament 2026-11-19): the
    /// same goal for any other seat that reaches for the Statue
    /// (`statue_harbor_seat`: a Science seat under
    /// `science-seat-builds-the-statue` from turn 120, a Culture or Religious
    /// seat under `culture-and-religion-build-the-statue`). Live Deity
    /// Science seats of Tournament 1 adopted Civil Engineering at t166 and
    /// t177 (Egypt civvis-20261119T200436Z claimed the Statue at t172 on 16
    /// points and lost at t183) or never; the day's Science-seat Statue wins
    /// claimed it by t134-143.
    pub(super) fn diplo_statue_civic_goal(&self, g: &Game, pid: usize) -> Option<&'static str> {
        if !g.victory_conditions.diplomatic {
            return None;
        }
        // `statue-civic-skips-the-tier-two-wait` carries this branch with it.
        let diplomacy = (self.diplo_seat_statue_civic_first
            || self.statue_civic_beside_the_harbor
            || self.statue_civic_skips_the_tier_two_wait)
            && !self.lane_lost
            && self.active_victory_target(g) == Some(VictoryTarget::Diplomacy);
        // `diplo-seat-statue-harbor-2` carries this branch with it.
        let racer = (self.racer_seat_statue_civic_first || self.diplo_seat_statue_harbor_2)
            && self.active_victory_target(g) != Some(VictoryTarget::Diplomacy)
            && self.statue_harbor_seat(g);
        if !(diplomacy || racer) {
            return None;
        }
        let player = &g.players[pid];
        if player.civics.contains(&crate::name!("civil_engineering")) {
            return None;
        }
        let tier_two = ["divine_right", "exploration", "reformed_church"]
            .iter()
            .any(|civic| player.civics.contains(&Name::new(civic)));
        // `statue-civic-skips-the-tier-two-wait`: a Diplomatic seat does not
        // wait for a tier-two government civic. See
        // `advanced/statue_civic_skips_the_tier_two_wait.rs`.
        let skips = diplomacy && self.statue_civic_skips_the_wait(g);
        if !(tier_two || skips) || !Self::statue_still_open(g) {
            return None;
        }
        let ours = g.player_city_ids(pid);
        let harbor = ours
            .iter()
            .filter_map(|cid| g.cities.get(cid))
            .any(|city| Self::has_statue_harbor(g, city));
        // `statue-civic-beside-the-harbor`: a Diplomatic seat does not wait
        // for the Harbor to be queued; one buildable in time is enough.
        let harbor = harbor
            || (diplomacy
                && self.statue_civic_beside_the_harbor
                && ours
                    .iter()
                    .any(|cid| Self::statue_harbor_site(g, pid, *cid).is_some()));
        harbor.then_some("civil_engineering")
    }

    /// Whether a Harbor at `harbor` leaves the Statue of Liberty a site: a free
    /// coast tile of `city`'s, not a reef, within three tiles of the centre, beside land
    /// and beside the Harbor (`wonder_sites`' rule for a water, coast wonder
    /// with `adjacent_district: harbor`). Live Immortal
    /// civvis-20261030T173341Z held Harbors in Corinth (24 Production) and
    /// Ephesus (39) whose coast offered the Statue nothing, and the only offer
    /// was Megara's, at 10 Production and 62 turns.
    pub(super) fn statue_room(g: &Game, city: &crate::game::City, harbor: Pos) -> bool {
        g.nbrs(harbor).into_iter().any(|pos| {
            pos != city.pos
                && city.owned_tiles.contains(&pos)
                && g.wdist(pos, city.pos) <= 3
                && g.map.tiles.get(&pos).is_some_and(|tile| {
                    tile.terrain == "coast"
                        && !Game::reef_bars_a_wonder(tile)
                        && !tile.flooded
                        && tile.district.is_none()
                        && tile.district_foundation.is_none()
                        && tile.wonder.is_none()
                        && tile.resource.as_ref().is_none_or(|resource| {
                            matches!(
                                g.rules.resources[resource].class.as_str(),
                                "bonus" | "artifact"
                            )
                        })
                })
                && g.nbrs(pos)
                    .into_iter()
                    .any(|next| g.map.get(next).is_some_and(|tile| !g.rules.is_water(tile)))
        })
    }

    /// Whether `city` holds or queues a Harbor that leaves the Statue a site.
    pub(super) fn has_statue_harbor(g: &Game, city: &crate::game::City) -> bool {
        city.districts.iter().any(|(district, pos)| {
            g.district_family(*district) == "harbor" && Self::statue_room(g, city, *pos)
        }) || city.queue.iter().any(|item| {
            matches!(item, Item::District { district, pos }
                    if g.district_family(*district) == "harbor"
                        && Self::statue_room(g, city, *pos))
        })
    }

    /// `cid`'s first Harbor on a site that leaves the Statue room, buildable
    /// within `STATUE_HARBOR_MAX_TURNS`, with its build turns.
    pub(super) fn statue_harbor_site(g: &Game, pid: usize, cid: u32) -> Option<(Item, f64)> {
        let city = g.cities.get(&cid)?;
        if g.city_has_district_family(city, crate::name!("harbor")) {
            return None;
        }
        let district = BasicAi::civ_district(g, pid, "harbor");
        let production = g.city_yields(cid).production.max(0.5);
        g.district_sites(cid, district)
            .into_iter()
            .filter(|pos| Self::statue_room(g, city, *pos))
            .map(|pos| Item::District { district, pos })
            .find(|item| g.can_produce(pid, cid, item))
            .map(|item| {
                let turns = g
                    .host_production_turns(cid, &item)
                    .unwrap_or_else(|| g.item_cost_for(pid, &item) / production);
                (item, turns)
            })
            .filter(|(_, turns)| *turns <= STATUE_HARBOR_MAX_TURNS)
    }

    /// The city that should build the Statue's Harbor and the Harbor item,
    /// with its build turns. `None` with the gene off, for another target,
    /// once a strong enough city of ours holds or queues one, or when no city
    /// can build one in time. The claim itself reads
    /// [`Self::statue_harbor_item_in`].
    #[cfg(test)]
    pub(super) fn statue_harbor_item(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
    ) -> Option<(u32, Item, f64)> {
        self.statue_harbor_item_in(g, pid, plan, None)
    }

    /// [`Self::statue_harbor_item`] among the cities in `only` when given
    /// (`statue-claims-run-behind-the-front`: the rear cities under the
    /// war hold). Every city of ours with `None`.
    pub(super) fn statue_harbor_item_in(
        &self,
        g: &Game,
        pid: usize,
        plan: &StrategicPlan,
        only: Option<&BTreeSet<u32>>,
    ) -> Option<(u32, Item, f64)> {
        // One memo for the whole sweep; see `Game::query_memo`.
        let _memo = g.query_memo();
        if !self.statue_harbor_on() || !self.statue_harbor_seat(g) || !Self::statue_still_open(g) {
            return None;
        }
        let ours = g.player_city_ids(pid);
        let (best_production, cid, item) = ours
            .iter()
            .copied()
            .filter(|cid| {
                let city = &g.cities[cid];
                plan.threatened_city != Some(*cid)
                    && !(city.last_attacked > 0 && g.turn.saturating_sub(city.last_attacked) <= 4)
                    && only.is_none_or(|rear| rear.contains(cid))
            })
            .filter_map(|cid| {
                Self::statue_harbor_site(g, pid, cid)
                    .map(|(item, turns)| (g.city_yields(cid).production, cid, item, turns))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(production, cid, item, turns)| (production, cid, (item, turns)))?;
        // Among `only` too: a Statue Harbor at the front serves no rear claim.
        let served = ours.iter().any(|other| {
            let city = &g.cities[other];
            only.is_none_or(|rear| rear.contains(other))
                && Self::has_statue_harbor(g, city)
                && g.city_yields(*other).production
                    >= STATUE_HARBOR_PRODUCTION_SHARE * best_production
        });
        if served {
            return None;
        }
        let (item, turns) = item;
        Some((cid, item, turns))
    }

    /// Whether `item` at the head of `cid` is the Statue's Harbor this gene
    /// claims: the delegated governor's rescoring leaves it alone. Always
    /// false with the gene off.
    pub(super) fn statue_harbor_holds(
        &self,
        g: &Game,
        pid: usize,
        cid: u32,
        plan: &StrategicPlan,
        item: &Item,
    ) -> bool {
        if !self.statue_harbor_on() || !self.statue_harbor_seat(g) || !Self::statue_still_open(g) {
            return false;
        }
        matches!(item, Item::District { district, .. } if g.district_family(*district) == "harbor")
            && g.cities.get(&cid).is_some_and(|city| {
                city.owner == pid
                    && plan.threatened_city != Some(cid)
                    && !g.city_has_district_family(city, crate::name!("harbor"))
            })
    }

    /// See the module. Exact no-op with the gene off or for another target.
    pub(super) fn claim_statue_harbor(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        self.claim_statue_harbor_in(g, pid, plan, None);
    }

    /// [`Self::claim_statue_harbor`] among the cities in `only` when given;
    /// see [`Self::statue_harbor_item_in`].
    pub(super) fn claim_statue_harbor_in(
        &self,
        g: &mut Game,
        pid: usize,
        plan: &StrategicPlan,
        only: Option<&BTreeSet<u32>>,
    ) {
        let Some((cid, harbor, turns)) = self.statue_harbor_item_in(g, pid, plan, only) else {
            return;
        };
        let at_major_war = g.players.iter().any(|other| {
            other.id != pid
                && other.alive
                && !other.is_barbarian
                && !other.is_minor
                && g.is_at_war(pid, other.id)
        });
        let head = g.cities[&cid].queue.first().cloned();
        if let Some(item) = &head {
            if self.early_settler_floor_holds(g, pid, cid, plan)
                || self.bound_granary_holds(g, pid, cid, plan, item)
                || self.capital_monument_holds(g, pid, cid, plan, item)
                || self.deterrence_unit_holds(g, pid, item)
                || self.idle_route_trader_holds(g, pid, cid, plan, item)
                || self.backlog_builder_holds(g, pid, cid, plan, item)
                || self.capped_aqueduct_holds(g, pid, cid, plan, item)
                || !Self::culture_theater_may_defer(g, pid, cid, item, at_major_war)
            {
                return;
            }
        }
        let name = g.cities[&cid].name.clone();
        if g.apply(
            pid,
            &Action::Produce {
                city: cid,
                item: harbor.clone(),
            },
        )
        .is_ok()
        {
            think!(self.journal(), Cities, Decision,
                   "{name} claims its {} for the Statue of Liberty", Self::plain_item(&harbor);
                   "diplo-seat-statue-harbor: {turns:.1} turns, the strongest coastal city, \
                    ahead of {}",
                   head.map_or_else(|| "an idle queue".to_string(), |item| format!(
                       "{} (it keeps its progress)", Self::plain_item(&item))));
        }
    }
}

#[cfg(test)]
mod tests;
