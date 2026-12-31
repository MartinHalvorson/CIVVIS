//! One military unit's turn, stage by stage.
//!
//! [`AdvancedAi::advanced_military_step_with_decline`] holds the order of the stages. A
//! stage that settles the turn returns `Some(acted)`, and `None` hands the unit to the next.
//! The blow itself is in `strike_in_reach.rs`.

use super::*;

/// What the stages read about the unit whose turn it is. None of it changes before the unit
/// has acted, and a unit that has acted is done.
pub(super) struct Soldier<'a> {
    pub(super) pid: usize,
    pub(super) uid: u32,
    pub(super) plan: &'a StrategicPlan,
    pub(super) rules: Arc<crate::rules::Rules>,
    pub(super) kind: Name,
    pub(super) pos: Pos,
    pub(super) hp: i32,
    linked_to: Option<u32>,
    doctrine: UnitDoctrine,
    /// It has a charge to build something with.
    special_improver: bool,
    /// The empire has Settlers enough: one in reach is no prize.
    pub(super) decline_settlers: bool,
    /// The two exceptions among the Settlers next to it: one that nobody wants, and one of a
    /// rival, which is always worth taking while there is a place to send it.
    unwanted_settler_adjacent: bool,
    rival_settler_adjacent: bool,
    pub(super) holding_threatened_city: bool,
    /// The defender of a threatened city makes no detour for a captured civilian.
    protect_threatened_rescue: bool,
    /// Whether any site is left to settle: a long search, made at most once.
    practical_site: Option<bool>,
}

/// The wars a unit has to do with, once it has any.
pub(super) struct Front {
    pub(super) enemies: Vec<usize>,
    /// A home raider supplies a bounded defensive assignment, not a second
    /// major-war front. Remember this exact shape so responders keep their
    /// first claim while every other pre-war campaign unit can retain
    /// its staging order.
    pub(super) only_barbarians: bool,
    pub(super) group: Option<ForceGroup>,
    /// How far the unit strikes.
    pub(super) radius: i32,
}

impl<'a> Soldier<'a> {
    fn read(
        ai: &AdvancedAi,
        g: &Game,
        pid: usize,
        uid: u32,
        plan: &'a StrategicPlan,
        decline_settlers: bool,
    ) -> Self {
        let unit = &g.units[&uid];
        let holding_threatened_city = plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .is_some_and(|city| g.wdist(unit.pos, city.pos) <= 3);
        let mut soldier = Soldier {
            pid,
            uid,
            plan,
            rules: Arc::clone(&g.rules),
            kind: unit.kind,
            pos: unit.pos,
            hp: unit.hp,
            linked_to: unit.linked_to,
            doctrine: BasicAi::unit_doctrine(g, uid),
            special_improver: unit.charges > 0 && !g.rules.units[unit.kind].builds.is_empty(),
            decline_settlers,
            unwanted_settler_adjacent: false,
            rival_settler_adjacent: false,
            holding_threatened_city,
            protect_threatened_rescue: ai.base.barbarian_settler_capture && holding_threatened_city,
            practical_site: None,
        };
        soldier.read_adjacent_settlers(&ai.base, g);
        soldier
    }

    pub(super) fn spec(&self) -> &crate::rules::UnitSpec {
        &self.rules.units[self.kind]
    }

    pub(super) fn at_sea(&self) -> bool {
        self.spec().domain.as_deref() == Some("sea")
    }

    pub(super) fn wants_settler_of(&mut self, base: &BasicAi, g: &Game, owner: usize) -> bool {
        !base.minor && g.players[owner].is_major() && self.has_practical_site(base, g)
    }

    fn has_practical_site(&mut self, base: &BasicAi, g: &Game) -> bool {
        let pid = self.pid;
        *self
            .practical_site
            .get_or_insert_with(|| base.has_practical_settle_site(g, pid))
    }

    /// A barbarian-held settler is not an unwanted one under the
    /// `barbarian-settler-capture` gene: it is the capture of `captures_a_civilian`.
    /// An enemy major's settler is never declined merely because we already
    /// own a settler, provided at least one practical settle site exists.
    fn read_adjacent_settlers(&mut self, base: &BasicAi, g: &Game) {
        if !self.decline_settlers || g.war_mask_cached(self.pid) == Some(0) {
            return;
        }
        let barb_rescue = g.barb_pid.filter(|_| base.barbarian_settler_capture);
        let settler_name = crate::name!("settler");
        g.map.for_each_disk(self.pos, 1, |position| {
            if position == self.pos
                || (self.rival_settler_adjacent && self.unwanted_settler_adjacent)
            {
                return;
            }
            for other_id in g.unit_ids_at(position) {
                let other = &g.units[other_id];
                if other.owner == self.pid
                    || other.kind != settler_name
                    || !g.is_at_war(self.pid, other.owner)
                {
                    continue;
                }
                if self.wants_settler_of(base, g, other.owner) {
                    self.rival_settler_adjacent = true;
                } else if barb_rescue != Some(other.owner) {
                    self.unwanted_settler_adjacent = true;
                }
            }
        });
    }

    /// The Settler this ship carries.
    fn convoyed_settler(&self, g: &Game) -> Option<u32> {
        self.linked_to
            .filter(|_| self.at_sea())
            .filter(|peer| g.units.get(peer).is_some_and(|peer| peer.kind == "settler"))
    }
}

impl AdvancedAi {
    pub(in crate::ai::advanced) fn advanced_military_step_with_decline(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
        decline_settlers: bool,
    ) -> bool {
        if let Some(acted) = self.keeps_its_post(g, pid, uid, plan) {
            return acted;
        }
        let mut unit = Soldier::read(self, g, pid, uid, plan, decline_settlers);
        if let Some(acted) = self.recovers_or_returns(g, &unit) {
            return acted;
        }
        if let Some(acted) = self.takes_what_is_near(g, &mut unit) {
            return acted;
        }
        if let Some(acted) = self.plays_its_doctrine(g, &unit) {
            return acted;
        }
        let enemies = self.enemies_in_play(g, pid, uid);
        if enemies.is_empty() {
            return self.serves_in_peace(g, &unit);
        }
        // Combat can change occupancy, local power and the best focus target.
        // Movement cannot change the opposing force, so keep the existing
        // orders until an attack actually dirties them. The former
        // unconditional rebuild before every step made a turn with `n` units
        // repeatedly regroup and rescore all `n` after each unit moved.
        self.refresh_force_groups(g, pid, plan);
        // `siege-train` / `anvil`: a force whose objective is a city — an
        // enemy city to take, a city of ours to hold — plays the doctrine for
        // it in place of the per-unit scan and the group mover below. `None`
        // with both genes off. See `advanced/siege_train.rs`.
        if let Some(acted) = self.siege_doctrine_step(g, pid, uid, plan) {
            self.ordering(OrderStep::SiegeDoctrine);
            return acted;
        }
        let front = self.read_front(g, &unit, enemies);
        if self.strike_in_reach(g, &mut unit, &front) {
            return true;
        }
        if let Some(acted) = self.minds_its_own_errand(g, &unit, &front) {
            return acted;
        }
        if let Some(acted) = self.answers_the_raiders(g, &unit, &front) {
            return acted;
        }
        self.marches_to_war(g, &unit, &front)
    }

    // ---- what is settled before the unit is looked at

    /// The orders another planner has already given this unit.
    fn keeps_its_post(
        &mut self,
        g: &mut Game,
        pid: usize,
        uid: u32,
        plan: &StrategicPlan,
    ) -> Option<bool> {
        if self.builder_guard_reserved(uid) {
            self.ordering(OrderStep::Escort);
            return Some(self.base.fortify_or_stop(g, pid, uid));
        }
        // `battle-planner`: a unit the plan has already struck with, moved
        // or rotated out this turn stays where the plan put it. Always
        // false with the gene off. See `advanced/battle_planner.rs`.
        if self.battle_planner_claims(uid) {
            self.ordering(OrderStep::BattlePlanner);
            return Some(self.base.fortify_or_stop(g, pid, uid));
        }
        // `defend-force-holds-the-city`: a posted soldier strikes from its
        // post and holds it. `None` with the gene off or without a post. See
        // `advanced/defend_force_holds_the_city.rs`.
        if let Some(acted) = self.defend_hold_step(g, pid, uid) {
            self.ordering(OrderStep::DefendHold);
            return Some(acted);
        }
        // `capital-archers-before-the-surprise`: while a 2.5x major is
        // watched at the original capital, its best shooter keeps the City
        // Center and an empty one calls the nearest shooter home. `None` with
        // the gene off. See `advanced/capital_archers_before_the_surprise.rs`.
        if let Some(acted) = self.capital_archers_keeper_step(g, pid, uid) {
            self.ordering(OrderStep::CentreGarrison);
            return Some(acted);
        }
        // `score-seat-takes-what-pays` (graded): a centre we took keeps a
        // soldier, and an empty one takes one in reach. `None` with the graded
        // versions off. See `advanced/score_takes_what_pays.rs`.
        if let Some(acted) = self.score_take_garrison_step(g, pid, uid) {
            self.ordering(OrderStep::CentreGarrison);
            return Some(acted);
        }
        // `domination-target-gets-its-breaker`: before the war a Ram or Tower
        // for the lane's target walks to the army before its walls. `None`
        // with the gene off. See `advanced/domination_target_gets_its_breaker.rs`.
        if let Some(acted) = self.domination_breaker_step(g, pid, uid, plan) {
            self.ordering(OrderStep::Breaker);
            return Some(acted);
        }
        // `camp-stall-goes-home`: a soldier released from a closed camp's
        // party walks home while only that camp's guard is near. `None` with
        // the gene off. See `advanced/camp_stall_goes_home.rs`.
        let acted = self.camp_stall_home_step(g, pid, uid)?;
        self.ordering(OrderStep::Hold);
        Some(acted)
    }

    fn refresh_force_groups(&mut self, g: &Game, pid: usize, plan: &StrategicPlan) {
        if (self.victory_planning || self.objective_board) && self.force_groups_dirty {
            self.rebuild_force_groups(g, pid, plan);
            self.force_groups_dirty = false;
        }
    }

    // ---- first claims: the guard, the wounded, the scout

    fn recovers_or_returns(&mut self, g: &mut Game, unit: &Soldier) -> Option<bool> {
        let (pid, uid) = (unit.pid, unit.uid);
        let military = unit.spec().class == "military";
        if !unit.unwanted_settler_adjacent
            && self.victory_planning
            && military
            && self.condemn_step(g, pid, uid)
        {
            self.ordering(OrderStep::Condemn);
            return Some(true);
        }
        // A bound guard's first obligation is to rejoin its Settler.  The
        // default live shadow used to give this priority only while the pair
        // was already stacked; after a host frame separated them, recovery or
        // a military objective could spend the guard's turn and the bounded
        // Settler wait eventually resumed the march unprotected.  The
        // `civilian_out_of_reach` opt-in has always made that obligation
        // unconditional.  `settler_guard_holds` is the shipped live repair,
        // so its formationless shadow must do the same without changing the
        // deployed genome.
        if military
            && self.guard_is_bound_to_any_settler(uid)
            && (self.settler_guard_holds_on() && self.formationless_settler_escort())
        {
            if let Some(acted) = self.stacked_guard_step(g, pid, uid) {
                self.ordering(OrderStep::Escort);
                return Some(acted);
            }
        }
        if unit.unwanted_settler_adjacent || unit.holding_threatened_city {
            return None;
        }
        // `swap-rotation`: a wounded unit holding a front trades places with
        // the fresh unit behind it, so the line does not open when it
        // leaves. Ahead of recovery deliberately — recovery is what walks it
        // away. `None` with the gene off. See `advanced/swap_rotation.rs`.
        if let Some(acted) = self.swap_rotation_step(g, pid, uid) {
            self.ordering(OrderStep::SwapRotation);
            return Some(acted);
        }
        if !self.holds_its_siege_post(g, unit) {
            if let Some(acted) = self.base.healing_step(g, pid, uid) {
                self.ordering(OrderStep::Healing);
                return Some(acted);
            }
        }
        // Keep distant discovery ahead of routine military work. An
        // expiring interception goes through the peacetime ladder so
        // guards, defence and immediate rewards can still intervene.
        let scout = if self.scout_intercepts(g, uid) {
            self.native_capital_observer_step(g, pid, uid)
        } else {
            self.scout_pass_step(g, pid, uid)
                .or_else(|| self.distance_scout_step(g, pid, uid))
        };
        if let Some(acted) = scout {
            self.ordering(OrderStep::Explorer);
            return Some(acted);
        }
        let acted = self.domination_upgrade_return_step(g, pid, uid, unit.plan)?;
        self.ordering(OrderStep::UpgradeReturn);
        Some(acted)
    }

    /// A healthy member of an active Domination siege keeps its post: the
    /// train priced the assault as a whole, the battle planner already
    /// leaves such a unit on its post (`active_siege_member`), and the
    /// siege step would otherwise never see it. The envelope
    /// evacuation in `healing_step`/`retreat_step` charges every enemy
    /// blow to the unit at once and remembers the danger for several
    /// turns. Live King civvis-20261004T033533Z (game 46): full-health
    /// Archers reached Mari's range-2 posts and were walked back to 3-4
    /// tiles every turn of Reduce (`move_to_evacuation_tile`); 4 shots in
    /// 9 turns, walls 100 -> 88. Only the wounded come out.
    ///
    /// A siege still in Stage too: its Stage step holds a gun back on the
    /// gun's own risk limit. Frame-0 replay of game 46 turn 140, after the
    /// rotation exemption freed the Babylon force: two 100-hp catapults
    /// were still held by this evacuation at 7-8 tiles and never reached
    /// the siege step.
    fn holds_its_siege_post(&self, g: &Game, unit: &Soldier) -> bool {
        unit.spec().class == "military"
            && unit.hp >= battle_planner::ROTATE_HP
            && (self.active_siege_member(g, unit.pid, unit.uid)
                || self.staging_siege_member(g, unit.pid, unit.uid))
    }

    // ---- the siege's own, and what lies within a few steps

    fn takes_what_is_near(&mut self, g: &mut Game, unit: &mut Soldier) -> Option<bool> {
        let (pid, uid, plan) = (unit.pid, unit.uid, unit.plan);
        // Refresh assignments before an incidental civilian pickup can pull a
        // siege member off its city's ring. The finisher was already protected
        // here; the shooters and screens need the same first decision.
        self.refresh_force_groups(g, pid, plan);
        if self.unit_is_reserved(uid) || self.assigned_to_a_siege(g, pid, uid) {
            if let Some(acted) = self.siege_doctrine_step(g, pid, uid, plan) {
                self.ordering(OrderStep::SiegeDoctrine);
                return Some(acted);
            }
        }
        if self.captures_a_civilian(g, unit) {
            self.ordering(OrderStep::CivilianCapture);
            return Some(true);
        }
        // See `opportunistic_war`: during a raid, pillage under our feet or
        // walk to the nearest prize. The adjacent capture above already took
        // anything one step away.
        if let Some(acted) = self.raid_prize_step(g, pid, uid, plan, unit.decline_settlers) {
            self.ordering(OrderStep::RaidPrize);
            return Some(acted);
        }
        if !unit.holding_threatened_city
            && !self.siege_needs_the_unit(g, pid, uid)
            && self.base.plunder_step(g, pid, uid)
        {
            self.ordering(OrderStep::RaidPrize);
            return Some(true);
        }
        None
    }

    fn assigned_to_a_siege(&self, g: &Game, pid: usize, uid: u32) -> bool {
        (self.siege_train || self.siege_positive_damage_budget)
            && self.force_groups.iter().any(|group| {
                group.domain == ForceDomain::Land
                    && group.units.contains(&uid)
                    && g.city_at(group.objective).is_some_and(|cid| {
                        g.cities[&cid].owner != pid && g.is_at_war(pid, g.cities[&cid].owner)
                    })
            })
    }

    fn captures_a_civilian(&mut self, g: &mut Game, unit: &mut Soldier) -> bool {
        let (pid, uid) = (unit.pid, unit.uid);
        let decline = unit.decline_settlers && !unit.rival_settler_adjacent;
        if self.base.capture_adjacent_civilian(g, pid, uid, decline) {
            return true;
        }
        // The gene's pursuit half: a capturable barbarian-held civilian a few
        // tiles out is walked onto rather than watched. #2075 enabled the
        // flag and never called this from here, so on the live seat the
        // pursuit existed only in `BasicAi::military_step`, which a major
        // does not run. A unit already assigned to a threatened city is the
        // exception: the live t83–84 run peeled Warrior 57 from Antium's
        // defense to chase a Barbarian Builder into the siege stack, then
        // lost the Warrior. Immediate adjacent captures were handled above;
        // this guard only refuses the multi-tile detour.
        // `invest-keeps-its-cavalry`: nor does a member an investing siege
        // counts on (see `siege_train::siege_needs_the_unit`); live Emperor
        // game 219's Knight 49 marched off after a civilian the turn its
        // train closed on the Maori capital.
        if !self.base.barbarian_settler_capture
            || unit.holding_threatened_city
            || (self.invest_keeps_its_cavalry && self.siege_needs_the_unit(g, pid, uid))
        {
            return false;
        }
        let decline = unit.decline_settlers && !self.rival_settler_in_reach(g, unit);
        self.base.pursue_capturable_civilian(g, pid, uid, decline)
    }

    /// Whether a rival's Settler that we would send somewhere stands within this turn's walk,
    /// but not next to the unit.
    fn rival_settler_in_reach(&self, g: &Game, unit: &mut Soldier) -> bool {
        let pid = unit.pid;
        let reach = g.units[&unit.uid].moves_left.floor() as i32;
        if reach < 2 || self.base.minor {
            return false;
        }
        let settler_name = crate::name!("settler");
        let mut in_reach = |other: &crate::game::Unit| {
            other.kind == settler_name
                && (2..=reach).contains(&g.wdist(unit.pos, other.pos))
                && unit.has_practical_site(&self.base, g)
        };
        let Some(mut mask) = g.war_mask_cached(pid) else {
            return g.units.values().any(|other| {
                other.owner != pid
                    && g.players[other.owner].is_major()
                    && g.is_at_war(pid, other.owner)
                    && in_reach(other)
            });
        };
        while mask != 0 {
            let owner = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            if owner == pid || !g.players[owner].is_major() {
                continue;
            }
            let mut found = false;
            g.units.with_owner_ids(owner, |uids| {
                found = uids.iter().any(|other| in_reach(&g.units[other]));
            });
            if found {
                return true;
            }
        }
        false
    }

    // ---- what its kind is for

    fn plays_its_doctrine(&mut self, g: &mut Game, unit: &Soldier) -> Option<bool> {
        let (pid, uid) = (unit.pid, unit.uid);
        if matches!(
            unit.doctrine,
            UnitDoctrine::AirDefense | UnitDoctrine::AirStrike
        ) {
            self.ordering(OrderStep::Air);
            let Some(action) = self.advanced_air_action(g, pid, uid, unit.plan) else {
                return Some(false);
            };
            let strikes = matches!(
                &action,
                Action::AirStrike { .. } | Action::PriorityTarget { .. }
            );
            return Some(self.apply_doctrine(g, pid, &action, strikes));
        }
        if let Some(acted) = self.settler_escort_step(g, pid, uid, unit.plan) {
            self.ordering(OrderStep::Escort);
            return Some(acted);
        }
        if let Some(action) = self.base.doctrine_action(g, pid, uid) {
            self.ordering(OrderStep::DoctrineAction);
            let strikes = matches!(
                &action,
                Action::Attack { .. }
                    | Action::Ranged { .. }
                    | Action::AirStrike { .. }
                    | Action::PriorityTarget { .. }
            );
            return Some(self.apply_doctrine(g, pid, &action, strikes));
        }
        if unit.unwanted_settler_adjacent {
            return None;
        }
        let city = self.occupation_garrison_target(g, pid, uid)?;
        self.ordering(OrderStep::Garrison);
        Some(if unit.pos != city {
            self.base.step_toward(g, pid, uid, city)
        } else {
            self.base.fortify_or_stop(g, pid, uid)
        })
    }

    /// Apply `action`; one that `strikes` changes the picture the force groups were made from.
    fn apply_doctrine(&mut self, g: &mut Game, pid: usize, action: &Action, strikes: bool) -> bool {
        let acted = g.apply(pid, action).is_ok();
        self.force_groups_dirty |= acted && strikes;
        acted
    }

    // ---- who there is to fight

    fn enemies_in_play(&self, g: &Game, pid: usize, uid: u32) -> Vec<usize> {
        let mut enemies: Vec<usize> = if let Some(mut mask) = g.war_mask_cached(pid) {
            let mut out = Vec::new();
            while mask != 0 {
                let id = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let p = &g.players[id];
                if p.id != pid && p.alive && !p.is_barbarian {
                    out.push(p.id);
                }
            }
            out
        } else {
            g.players
                .iter()
                .filter(|p| p.id != pid && p.alive && !p.is_barbarian && g.is_at_war(pid, p.id))
                .map(|p| p.id)
                .collect()
        };
        // ★★★★★ A RAIDER PILLAGING INSIDE THE EMPIRE IS A WAR AT HOME.
        //
        // The filter above deliberately keeps the barbarian seat out of the
        // campaign machinery — a camp is not a war objective. But this same
        // list feeds the attack scan, `barbarian_response_objective`,
        // `nearest_enemy` and the tactical step, so excluding barbarians here
        // left every one of those layers blind to raiders: with no major war
        // on, `enemies` was empty and each soldier took the peacetime path
        // while barbarians pillaged home districts unanswered (observed on
        // live run `civvis-20260807T172510Z`, turns 40+, six idle military
        // units). Barbarian response must remain active during peace.
        //
        // Admit the barbarian seat exactly when it has a presence within
        // `HOME_THREAT_RADIUS` of one of our cities. `nearest_enemy`'s own
        // near-home and exchange-score gates keep the chase bounded.
        // No `alive` test on the seat: a barbarian player holds no cities, so
        // on several rosters it reads `alive = false` while its raiders are
        // very much on the board. The presence check is the liveness test.
        //
        if let Some(barb) = g.barb_pid {
            if self.base.barbarian_tactics_enabled()
                && !enemies.contains(&barb)
                && (self.raiders_are_home(g, pid)
                    || self.base.has_harmless_naval_xp_shot(g, pid, uid)
                    || self.wonder_clearance.iter().any(|(settler, r)| {
                        r.units.contains(&uid)
                            && self.wonder_clearance_site(g, pid, *settler).is_some()
                    }))
            {
                enemies.push(barb);
            }
        }
        enemies
    }

    fn raiders_are_home(&self, g: &Game, pid: usize) -> bool {
        self.base
            .barbarian_presence_at_home_for_controller(g, pid, crate::ai::HOME_CAMP_RADIUS)
    }

    fn read_front(&self, g: &Game, unit: &Soldier, enemies: Vec<usize>) -> Front {
        Front {
            only_barbarians: enemies.len() == 1 && g.barb_pid == Some(enemies[0]),
            enemies,
            group: self
                .force_groups
                .iter()
                .find(|group| group.units.contains(&unit.uid))
                .cloned(),
            radius: if unit.spec().has_ranged_attack() {
                g.unit_attack_range(unit.uid).max(1)
            } else {
                1
            },
        }
    }

    // ---- nobody to fight

    fn serves_in_peace(&mut self, g: &mut Game, unit: &Soldier) -> bool {
        let (pid, uid) = (unit.pid, unit.uid);
        // `opening-escort-stays-with-the-settler`: a cityless seat's
        // soldier nearest its first Settler keeps to it, and a lone
        // soldier holds the one city, before any errand below. `None`
        // with the gene off. See
        // `advanced/opening_escort_stays_with_the_settler.rs`.
        if let Some(acted) = self.opening_escort_step(g, pid, uid) {
            self.ordering(if g.cities.with_ids_for_owner(pid, <[u32]>::is_empty) {
                OrderStep::Escort
            } else {
                OrderStep::Garrison
            });
            return acted;
        }
        // Camps are captured by entering their tile rather than attacking,
        // so an adjacent empty one must be claimed before this field unit
        // is sent to a longer village, escort, or pre-war staging order.
        // The helper asks current player vision and engine movement first.
        if !unit.unwanted_settler_adjacent
            && self.base.clear_adjacent_empty_barbarian_camp(g, pid, uid)
        {
            self.ordering(OrderStep::Camp);
            return true;
        }
        // A newly charted village is an expiring reward, so resolve it
        // before this otherwise idle unit is assigned to a pre-war staging
        // ring or an incidental camp errand. The shared selector gives
        // Scouts the long chase and admits only a nearby military fallback;
        // Settlers and Builders stay on their own movement paths.
        if self.base.village_seeking && self.base.village_collection_step(g, pid, uid) {
            self.ordering(OrderStep::Explorer);
            return true;
        }
        if let Some(settler) = unit.convoyed_settler(g) {
            return self.convoy_sails(g, unit, settler);
        }
        // ★★★★ THE SEA SCOUT SAILED ONLY IN WARTIME. The explorer
        // roster was consulted on the tactical path alone, and
        // this branch — no major at war, no raider at home — handed
        // every hull to `BasicAi::military_step`, whose own enemy list
        // always holds the barbarian seat (`is_at_war` says so for
        // every major), so it took the ship to `peacetime_step` with
        // `at_war = true`, where a non-Recon unit never explores. On
        // the live seat that is most of the game: the sea's eye
        // stood down between wars. Same roster, same turn, here too.
        if unit.at_sea() && self.is_naval_explorer(g, pid, uid) {
            if let Some(acted) = self.explorer_turn(g, pid, uid) {
                self.ordering(OrderStep::Explorer);
                return acted;
            }
        }
        // `duel-capital-keeps-the-guard`: the duel capital's guard walks
        // home and holds before any staging or errand below. `None` with
        // the gene off.
        if let Some(acted) = self.duel_capital_guard_post(g, pid, uid) {
            self.ordering(OrderStep::DefendHold);
            return acted;
        }
        if let Some(acted) = self.takes_its_prewar_place(g, unit) {
            return acted;
        }
        if let Some(acted) = self.spends_its_charge(g, unit) {
            return acted;
        }
        if let Some(acted) = self.camp_errand(g, unit) {
            return acted;
        }
        // `pass-picket-2`: a unit nothing above wanted takes its recon
        // order — the post toward a neighbour once nothing is left to
        // explore. See `advanced/recon_disruption.rs`.
        if !unit.holding_threatened_city {
            if let Some(acted) = self.recon_disruption_step(g, pid, uid) {
                self.ordering(OrderStep::Picket);
                return acted;
            }
        }
        // The advanced rescue gene is also present in the BasicAi fallback
        // below. Once this plan has marked a nearby city as threatened,
        // do not let that fallback reopen the same civilian detour after
        // the advanced branches deliberately refused it. There is no
        // visible combat target left in this branch, so holding the
        // defender is the safe answer until the next frame refreshes the
        // threat picture.
        if unit.protect_threatened_rescue {
            self.ordering(OrderStep::Garrison);
            return self.base.fortify_or_stop(g, pid, uid);
        }
        self.ordering(OrderStep::Peacetime);
        self.base.military_step(g, pid, uid)
    }

    /// Carry the Settler on board to its site, or wait with it.
    fn convoy_sails(&mut self, g: &mut Game, unit: &Soldier, settler: u32) -> bool {
        let (pid, uid) = (unit.pid, unit.uid);
        self.ordering(OrderStep::Escort);
        if let Some(target) = self.settler_targets.get(&settler).copied() {
            let approach = BasicAi::naval_approach(g, uid, target).unwrap_or(target);
            if approach != unit.pos && self.base.step_toward(g, pid, uid, approach) {
                return true;
            }
        }
        self.base.fortify_or_stop(g, pid, uid)
    }

    fn takes_its_prewar_place(&mut self, g: &mut Game, unit: &Soldier) -> Option<bool> {
        if let Some(acted) = self.native_prewar_capital_post(g, unit.pid, unit.uid) {
            self.ordering(OrderStep::DefendHold);
            return Some(acted);
        }
        let acted = self.campaign_staging_step(g, unit.pid, unit.uid, unit.plan)?;
        self.ordering(OrderStep::Staging);
        Some(acted)
    }

    fn spends_its_charge(&mut self, g: &mut Game, unit: &Soldier) -> Option<bool> {
        if !unit.special_improver {
            return None;
        }
        let strategy = unit.plan.strategy;
        let acted = self.advanced_special_improver_step(g, unit.pid, unit.uid, strategy)?;
        self.ordering(OrderStep::Improver);
        Some(acted)
    }

    /// The camp errand. This branch IS peacetime — the enemy list is
    /// empty — and it is where every unclaimed military unit exits to
    /// the Basic fallback, whose wander produces the incidental
    /// clears the barbarian-ledger baseline counted. A couple of
    /// claimed hunters convert nearby camps into gold, era score,
    /// and boost progress instead. Deliberately NOT the barbarian-response
    /// path (that machinery prices a camp as a threat of strength
    /// 0.0 and lost its native slot for hovering beside raiders):
    /// the errand prices a camp as income, behind the same exchange
    /// gate as any other attack, so an outmatched guard keeps its
    /// tile. A defended camp is handed to the tactical mover from
    /// march distance, not attack radius — the plain walker prices
    /// threat-adjacent tiles and hovered two tiles from the guard
    /// for twelve turns in this pin's first trace, and no attack
    /// scan runs in this branch to take the adjacent trade.
    fn camp_errand(&mut self, g: &mut Game, unit: &Soldier) -> Option<bool> {
        let (pid, uid) = (unit.pid, unit.uid);
        if !self.base.camp_bounty {
            return None;
        }
        let camp = self.base.camp_bounty_target(g, pid, uid)?;
        self.ordering(OrderStep::Camp);
        let guards = g.unit_ids_at(camp);
        let defended = guards
            .iter()
            .any(|oid| Some(g.units[oid].owner) == g.barb_pid);
        if !defended {
            // Walking onto the empty camp is the clear itself.
            return self.base.step_toward(g, pid, uid, camp).then_some(true);
        }
        // The errand closes and attacks itself. The tactical
        // mover cannot finish this job: its threat penalty
        // (~8 beside an ancient guard) always outweighs its
        // closing progress (~3.5), which is survivable
        // against a raider that eventually walks into reach
        // and a deadlock against a fortified guard that
        // never moves — the errand's first trace hovered at
        // distance two indefinitely. The exchange gate in
        // `camp_bounty_target` already priced this fight, so
        // march by engine pathing and take it.
        let spec = unit.spec();
        let d = g.wdist(g.units[&uid].pos, camp);
        if spec.has_ranged_attack() && d <= g.unit_attack_range(uid) {
            let shot = Action::Ranged {
                unit: uid,
                target: camp,
            };
            return Some(g.apply(pid, &shot).is_ok());
        }
        if spec.is_melee_capable() && d == 1 {
            let blow = Action::Attack {
                unit: uid,
                target: camp,
            };
            return Some(g.apply(pid, &blow).is_ok());
        }
        let stop = if spec.has_ranged_attack() {
            g.unit_attack_range(uid).max(1)
        } else {
            1
        };
        let next = g
            .route_step(uid, camp, stop)
            .filter(|next| g.can_move(uid, *next));
        Some(match next {
            Some(next) => self.base.path_move(g, pid, uid, next),
            None => self.base.fortify_or_stop(g, pid, uid),
        })
    }

    // ---- at war, with nothing worth striking in reach

    fn minds_its_own_errand(
        &mut self,
        g: &mut Game,
        unit: &Soldier,
        front: &Front,
    ) -> Option<bool> {
        let (pid, uid) = (unit.pid, unit.uid);
        // `napoleon-flank-premortem`: a lone soldier whose tile reads fatal
        // against every hostile in reach steps to the safest neighbour before
        // it marches. `None` with the gene off. See
        // `advanced/napoleon_maxims.rs`.
        if let Some(acted) = self.napoleon_flank_step(g, pid, uid, &front.enemies) {
            self.ordering(OrderStep::Withdraw);
            self.force_groups_dirty = true;
            return Some(acted);
        }
        if let Some(acted) = self.wonder_clearance_step(g, pid, uid) {
            self.ordering(OrderStep::Escort);
            self.force_groups_dirty |= acted;
            return Some(acted);
        }
        if let Some(settler) = unit.convoyed_settler(g) {
            if !Self::enemy_on_the_water(g, &front.enemies) {
                return Some(self.convoy_sails(g, unit, settler));
            }
        }
        if unit.unwanted_settler_adjacent {
            self.ordering(OrderStep::Hold);
            return Some(self.base.fortify_or_stop(g, pid, uid));
        }
        // Up to two free ships are the sea's scouts while water remains dark.
        // Combat, escort, and recovery already had their chance above, so this
        // only spends hulls that have no more immediate job. See
        // `naval_explorer`.
        let naval_explorer = self.is_naval_explorer(g, pid, uid);
        if (unit.doctrine == UnitDoctrine::Recon && self.base.should_explore(g, pid, uid, true))
            || naval_explorer
        {
            if let Some(acted) = self.explorer_turn(g, pid, uid) {
                self.ordering(OrderStep::Explorer);
                return Some(acted);
            }
        }
        // A charged military unique still gets every immediate combat, escort,
        // civilian-capture, and recovery decision above. If none claimed it,
        // use its charge as a strategic job before sending it on an otherwise
        // distant campaign march.
        self.spends_its_charge(g, unit)
    }

    fn enemy_on_the_water(g: &Game, enemies: &[usize]) -> bool {
        enemies.iter().any(|enemy| {
            let mut afloat = false;
            g.units.with_owner_ids(*enemy, |uids| {
                afloat = uids.iter().any(|uid| BasicAi::waterborne(g, *uid));
            });
            afloat
        })
    }

    /// Holding a city against a nearby barbarian outranks the campaign march.
    /// A production seat (which routes every military unit through here)
    /// otherwise watched raiders pillage its home districts while its army
    /// staged on a border it was not even at war across. The dedicated
    /// response budgets its responders, and a responder it claims marches:
    /// the wartime mover holds a unit outside the enemy's move-and-attack
    /// reach, right for a front, wrong for a raider, which it hovers two
    /// tiles from forever while the districts burn. Close instead; once the
    /// threat is inside this unit's own attack radius `strike_in_reach`
    /// takes the trade on the next pass, and even trades against barbarians
    /// are worth taking.
    fn answers_the_raiders(&mut self, g: &mut Game, unit: &Soldier, front: &Front) -> Option<bool> {
        let (pid, uid) = (unit.pid, unit.uid);
        if self.raiders_are_home(g, pid) {
            if let Some(barb) = g.barb_pid.filter(|barb| front.enemies.contains(barb)) {
                if let Some(acted) = self.defends_home_from(g, unit, front.radius, &[barb]) {
                    return Some(acted);
                }
            }
        }
        // A camp outside the local barbarian-response radius may still be a
        // one-step clear beside this unit. Immediate combat, civilian capture,
        // recovery, escorts, and any local defense above keep their priority.
        if self.base.clear_adjacent_empty_barbarian_camp(g, pid, uid) {
            self.ordering(OrderStep::Camp);
            return Some(true);
        }
        // The defender's claim above is deliberately bounded to the nearest
        // half-army. Let the unclaimed remainder keep assembling on its
        // campaign ring rather than falling through to the barbarian tactical
        // path, which treats the foreign objective as a one-tile approach and
        // pulls correctly staged units out of position. Major wars continue to
        // use their existing group and reinforcement path unchanged.
        if !front.only_barbarians {
            return None;
        }
        // Adjacent threats and real combat responses already had first
        // claim. A distant raider does not pull every capital shooter
        // away from a major siege column that has not yet declared.
        self.takes_its_prewar_place(g, unit)
    }

    fn defends_home_from(
        &mut self,
        g: &mut Game,
        unit: &Soldier,
        radius: i32,
        raiders: &[usize],
    ) -> Option<bool> {
        let (pid, uid) = (unit.pid, unit.uid);
        self.ordering(OrderStep::BarbarianResponse);
        // `tactical_step` keeps a melee unit at attack range from its
        // target, but an empty camp has no defender to attack. Once an
        // actual city garrison has had first claim, enter this free camp
        // rather than ending the turn beside it.
        if self.base.barbarian_garrison_step(g, pid, uid, raiders)
            || self.base.clear_adjacent_empty_barbarian_camp(g, pid, uid)
        {
            return Some(true);
        }
        let threat = self
            .base
            .barbarian_response_objective(g, pid, uid, raiders)?;
        if g.wdist(unit.pos, threat) > radius && self.base.step_toward(g, pid, uid, threat) {
            return Some(true);
        }
        Some(
            self.base
                .tactical_step(g, pid, uid, threat, raiders, radius),
        )
    }

    fn marches_to_war(&mut self, g: &mut Game, unit: &Soldier, front: &Front) -> bool {
        let (pid, uid, enemies) = (unit.pid, unit.uid, &front.enemies);
        let campaign = self.campaign_objective(g, unit, enemies);
        // Rear reinforcements march before taking group orders: Hold is
        // correct for a front force that is locally outnumbered, and wrong
        // for the standing-still trickle at home that will never be locally
        // superior anywhere. Homeland claims all ran above, and the step
        // stands down empire-wide while any city is threatened.
        let group = front.group.as_ref();
        if let Some(acted) = self.wartime_reinforcement_step(g, pid, uid, unit.plan, group, enemies)
        {
            self.ordering(OrderStep::Reinforcement);
            self.force_groups_dirty = true;
            return acted;
        }
        if let Some(orders) = group {
            // A group has its own orders. The fallback campaign may
            // name a distant city even when the force is just gathering.
            if unit.plan.target_city.is_none()
                && unit.plan.threatened_city.is_none()
                && self.fresh_war_keeps_the_post(g, pid, uid, orders)
            {
                self.ordering(OrderStep::CentreGarrison);
                return self.base.fortify_or_stop(g, pid, uid);
            }
            self.ordering(OrderStep::Coordinated);
            let decline = unit.decline_settlers;
            return self.coordinated_tactical_step(g, pid, uid, orders, enemies, decline);
        }
        let Some(target) = campaign else {
            // Nothing this unit is willing to fight: explore or garrison
            // rather than shadowing a raider it will never strike.
            self.ordering(OrderStep::Peacetime);
            return self.base.peacetime_step_with_dry_land(
                g,
                pid,
                uid,
                !enemies.is_empty(),
                self.plays_planning_rules(),
            );
        };
        self.ordering(OrderStep::Tactical);
        self.base
            .tactical_step(g, pid, uid, target, enemies, front.radius)
    }

    /// Where a unit without a group goes: to whoever threatens a city of ours, else to the
    /// city the plan is after, else to the nearest enemy.
    fn campaign_objective(&self, g: &Game, unit: &Soldier, enemies: &[usize]) -> Option<Pos> {
        let (pid, uid) = (unit.pid, unit.uid);
        let is_soldier = |other: &crate::game::Unit| {
            enemies.contains(&other.owner) && g.rules.units[other.kind].class == "military"
        };
        let threat = unit
            .plan
            .threatened_city
            .and_then(|cid| g.cities.get(&cid))
            .and_then(|city| {
                g.units
                    .values()
                    .filter(|u| {
                        enemies.contains(&u.owner)
                            && (!unit.protect_threatened_rescue || is_soldier(u))
                            && g.wdist(city.pos, u.pos) <= 7
                    })
                    .min_by_key(|u| (g.wdist(unit.pos, u.pos), u.id))
                    .map(|u| u.pos)
            });
        if unit.at_sea() {
            return threat
                .filter(|pos| g.map.get(*pos).is_some_and(|tile| g.rules.is_water(tile)))
                .or_else(|| self.base.nearest_enemy_for_unit(g, pid, uid, enemies));
        }
        let target_city = || {
            let city = g.cities.get(&unit.plan.target_city?)?;
            Some(city.pos)
        };
        threat.or_else(target_city).or_else(|| {
            let nearest = self.base.nearest_enemy(g, pid, uid, enemies)?;
            // A threatened-city defender may still join a real fight,
            // but must not treat a nearby Barbarian Builder as a
            // combat objective after the dedicated rescue detour was
            // refused. The live t83–84 run selected exactly that
            // civilian through this fallback and lost Warrior 57.
            let worth_it = !unit.protect_threatened_rescue
                || g.city_at(nearest).is_some()
                || g.unit_ids_at(nearest)
                    .iter()
                    .any(|other| is_soldier(&g.units[other]));
            worth_it.then_some(nearest)
        })
    }
}
