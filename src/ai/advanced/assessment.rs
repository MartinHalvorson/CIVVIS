//! The turn's assessment: how `AdvancedAi` reads the board before it acts.
//!
//! [`AdvancedAi::assess`] builds the turn's `StrategicPlan` by answering five
//! questions in order, each from the answers before it:
//!
//! 1. how the empire stands ([`Field`], here);
//! 2. how many cities it wants (`city_target.rs`, from the land in `land.rs`);
//! 3. which grand strategy it follows (`posture.rs`);
//! 4. which rival the campaign is aimed at (`front.rs`);
//! 5. which of that rival's cities comes first (`objective.rs`).
//!
//! The rest of this file is the distances and gates those answers share with
//! the rest of the controller.

use super::*;

mod city_target;
mod front;
mod land;
mod objective;
mod posture;

/// The empire and its rivals as this assessment finds them.
struct Field {
    cities: Vec<u32>,
    my_power: f64,
    major_rivals: Vec<usize>,
    /// Everyone at war with us who may own a city, city-states included.
    wartime_rivals: Vec<usize>,
    wartime_majors: Vec<usize>,
    raid_only_war: bool,
    strongest_rival: f64,
    /// The power the Recovery posture is measured against.
    recovery_opponent_power: f64,
    /// Infinite when nobody is in reach.
    weakest_rival: f64,
    threatened_city: Option<u32>,
    active_victory_target: Option<VictoryTarget>,
    specialization_active: bool,
}

impl Field {
    fn at_war(&self) -> bool {
        !self.wartime_rivals.is_empty()
    }

    fn science_targeted(&self) -> bool {
        self.active_victory_target == Some(VictoryTarget::Science)
    }

    /// The bar for a war we choose.
    fn can_take_the_weakest(&self) -> bool {
        self.my_power > self.weakest_rival * 1.80 + 20.0
    }
}

/// How many cities the plan wants, and whether a Settler has somewhere to go.
struct Settling {
    desired_cities: usize,
    has_site: bool,
}

/// What may claim the plan ahead of the victory lane.
struct Claims<'g> {
    emergency: Option<&'g crate::game::Emergency>,
    /// Basil's kit is ours, with a religion or Divine Right in hand.
    tagma_timing: bool,
    /// The rival about to win, and the strategy that answers it.
    denial: Option<(usize, GrandStrategy)>,
    /// The owner and the city whose capture completes Domination.
    domination_finish: Option<(usize, u32)>,
    score_take: Option<score_takes_what_pays::ScoreTake>,
    culture_pressures: BTreeMap<usize, i32>,
}

impl Claims<'_> {
    fn culture_pressure(&self, rival: usize) -> Option<i32> {
        self.culture_pressures.get(&rival).copied()
    }
}

/// The grand strategy, and why.
struct Posture {
    strategy: GrandStrategy,
    because: &'static str,
}

/// Where the campaign is aimed.
struct Front {
    rival: Option<usize>,
    /// The nearby rival a Domination plan at peace can open against.
    frontier: Option<usize>,
    /// The original capital a Domination plan wants next, and its owner.
    capital: Option<(usize, u32)>,
}

impl AdvancedAi {
    pub(super) fn assess(&self, g: &Game, pid: usize) -> StrategicPlan {
        // The outlook reads one immutable snapshot. Reuse city and empire
        // derivations across its rival and settlement comparisons.
        let _memo = g.query_memo();
        let mut field = self.field(g, pid);
        let settling = self.settling(g, pid, &field);
        let claims = self.claims(g, pid, &field);
        let posture = self.posture(g, pid, &field, &settling, &claims);
        // `no-city-limit` / `no-city-limit-2`: count the free seats that pay
        // and note the lifted settlement target the Settler paths read. The
        // plan keeps its own number, so `posture` above leaves its expansion
        // half when it did before. See `advanced/no_city_limit.rs`.
        self.note_no_city_limit_target(
            g,
            pid,
            settling.desired_cities,
            &field.cities,
            posture.strategy,
            field.threatened_city,
        );
        // `faith-war-is-no-front`: a running faith war's rival is not a front
        // the campaign target is chosen among. See
        // `advanced/faith_war_is_no_front.rs`.
        field.wartime_rivals = self.without_faith_war(g, pid, field.wartime_rivals);
        field.wartime_majors = self.without_faith_war(g, pid, field.wartime_majors);
        let front = self.front(g, pid, &field, &claims, posture.strategy);
        let (target_player, target_city) =
            self.objective(g, pid, &field, &claims, &posture, &front);
        StrategicPlan {
            strategy: posture.strategy,
            target_player,
            target_city,
            threatened_city: field.threatened_city,
            desired_cities: settling.desired_cities,
            assessed_turn: g.turn,
        }
    }

    fn field(&self, g: &Game, pid: usize) -> Field {
        let cities = g.player_city_ids(pid);
        // `stalled-expansion-hands-over-the-lane`: tick the settling clock
        // every turn, whichever branch answers. Nothing with the gene off.
        self.note_city_count(g, cities.len());
        let my_power = g.military_power(pid);
        let major_rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && p.is_major()
                    // A mirror retains empty seats for civilizations the host has
                    // not introduced. Their generated zero power must not make a
                    // real, met rival look weak enough to attack. This is part of
                    // live fog observation, not the frozen advanced_v1 anchor.
                    && (!self.battlefront_observation
                        || g.has_met(pid, p.id)
                        || g.is_at_war(pid, p.id))
            })
            .map(|p| p.id)
            .collect();
        // City-states follow their Suzerain into wars and can also be attacked
        // directly. Once hostilities exist they are real campaign actors, not
        // an uncoordinated side task for whichever unit happens to be nearby.
        // A public city count can prove a major still owns cities whose
        // locations this seat has not seen. Keep that war ahead of a joined
        // minor without manufacturing a city objective. An empty seat with
        // neither located cities nor this positive evidence cannot pin it.
        let wartime_rivals: Vec<usize> = g
            .players
            .iter()
            .filter(|p| {
                p.id != pid
                    && p.alive
                    && !p.is_barbarian
                    && g.is_at_war(pid, p.id)
                    && (!g.cities.with_ids_for_owner(p.id, <[u32]>::is_empty)
                        || (!p.is_minor && g.unseen_city_owners.contains(&p.id)))
            })
            .map(|p| p.id)
            .collect();
        let wartime_majors: Vec<usize> = wartime_rivals
            .iter()
            .copied()
            .filter(|rival| !g.players[*rival].is_minor)
            .collect();
        // See `opportunistic_war`: a raid is a bounded war the empire chose
        // for a prize, priced against that one neighbour. While it is the
        // only major war it neither pins the plan on Conquest nor drops it
        // into the power-gap Recovery a strong third party would trigger;
        // a threatened city still does.
        let raid_only_war = self.raid_only_war(g, pid);
        let strongest = |rivals: &[usize]| {
            rivals
                .iter()
                .map(|o| g.military_power(*o))
                .fold(0.0_f64, f64::max)
        };
        let strongest_rival = strongest(&major_rivals);
        // ⚠ `recovery_reads_the_war`: both family versions read the strongest
        // major we are fighting. Do not sum armies or discard a remote current
        // opponent: dedicated screens rejected both alternatives. Summing
        // cost 2.93 end techs and 36 science/turn versus off across 48 games;
        // filtering by campaign reach trailed v1 by 8.2 win points and 1.60
        // score-share points in its 24-game directional block. Off, preserve
        // the historical board-wide maximum. V2 differs in Recovery's economic
        // weights, not in whom the war reading sees or when the posture starts.
        let front_wartime_majors = self.without_faith_war(g, pid, wartime_majors.clone());
        let recovery_opponent_power = if self.recovery_reads_the_war {
            strongest(&front_wartime_majors)
        } else {
            strongest_rival
        };
        // ⚠ `elective_war_in_reach`: the weakest rival WE CAN REACH, by the
        // reach the campaign planner already requires. Off, this is the
        // weakest empire anywhere on the board, which is what the branch
        // below has always compared itself against. Infinity when nobody is
        // in reach, so the branch cannot fire — the correct reading of "there
        // is nobody nearby to take anything from".
        let weakest_rival = major_rivals
            .iter()
            .filter(|other| {
                !self.elective_war_in_reach || self.rival_is_in_campaign_reach(g, pid, **other)
            })
            .map(|o| g.military_power(*o))
            .fold(f64::INFINITY, f64::min);

        // `napoleon-cool-head`: the cool head's reading when it read this turn.
        let threatened_city = self.planned_threatened_city(g, pid);
        Field {
            cities,
            my_power,
            major_rivals,
            wartime_rivals,
            wartime_majors,
            raid_only_war,
            strongest_rival,
            recovery_opponent_power,
            weakest_rival,
            threatened_city,
            active_victory_target: self.active_victory_target(g),
            specialization_active: self.phase_specialization_active(g),
        }
    }

    /// Whether an elective war should yield the grand strategy to the lane the
    /// empire is already racing.
    ///
    /// See [`Self::elective_war_yields_to_a_lane`].
    pub(super) fn elective_war_yields(&self, g: &Game, pid: usize) -> bool {
        self.elective_war_yields_to_a_lane && self.victory_focus(g, pid).progress >= LIVE_LANE_FLOOR
    }

    /// Whether `rival` has a city within the campaign planner's own reach of
    /// one of ours.
    ///
    /// See [`Self::elective_war_in_reach`]. `CAMPAIGN_REACH` is
    /// `city_campaign`'s constant and its comment calls it "the same reach the
    /// declaration's `close_enough` already asks for"; this asks the same
    /// question of the same distance, so the branch that declares and the
    /// planner that has to prosecute cannot disagree about who is a
    /// neighbour.
    pub(super) fn rival_is_in_campaign_reach(&self, g: &Game, pid: usize, rival: usize) -> bool {
        let ours = g.player_city_ids(pid);
        if ours.is_empty() {
            return false;
        }
        let theirs = g.player_city_ids(rival);
        theirs.iter().any(|their| {
            let Some(their) = g.cities.get(their) else {
                return false;
            };
            ours.iter().any(|our| {
                g.cities.get(our).is_some_and(|our| {
                    g.wdist(our.pos, their.pos)
                        <= crate::ai::advanced::city_campaign::CAMPAIGN_REACH
                })
            })
        })
    }

    /// Break a stale march to an untouched city only when a different city
    /// of the same rival is already within the field army's short march.
    /// An army on the original siege ring, or damage to its defenses, keeps
    /// the existing commitment. In particular, an unwalled distant objective
    /// must not strand the army while a nearby open city builds its first wall.
    pub(super) fn stale_domination_objective_city(
        &self,
        g: &Game,
        pid: usize,
        prior_id: u32,
        strategy: GrandStrategy,
    ) -> Option<u32> {
        if !self.siege_commitment
            || strategy != GrandStrategy::Conquest
            || self.active_victory_target(g) != Some(VictoryTarget::Domination)
        {
            return None;
        }
        let prior = g.cities.get(&prior_id)?;
        let prior_wall_max = g.city_max_wall_hp(prior);
        if !g.is_at_war(pid, prior.owner)
            || !g.players[prior.owner].is_major()
            || prior.hp < CITY_MAX_HP
            || (prior_wall_max > 0 && prior.wall_hp < prior_wall_max)
        {
            return None;
        }
        let army = self.campaign_field_army(g, pid);
        let nearest = |pos| army.iter().map(|uid| g.wdist(g.units[uid].pos, pos)).min();
        let prior_distance = nearest(prior.pos)?;
        if prior_distance <= SIEGE_COMMITMENT_REACH {
            return None;
        }
        let prior_value = self.campaign_city_value(g, pid, prior, strategy);
        // `stale-swap-reads-the-march`: when the army's BODY (its median
        // unit) stands `2 * DOMINATION_FIRST_CAPTURE_MARCH` or more from the
        // old objective, the march itself is the cost the value margin never
        // priced, and a capital's bonus no longer holds it. Live King
        // civvis-20261005T124739Z (game 130) aimed at Delhi, India's walled
        // capital, from turn 144: army median 15-20 tiles, 0 of 10-12 units
        // staged, while walled Jabalpur stood 4 tiles from our city with our
        // nearest unit 3 away -- every distance gate below passed and the
        // 180-point capital bonus failed the margin. Only 2 of the 43 live
        // runs of October 5 ever took this swap.
        let march_stale = self.stale_swap_reads_the_march && {
            let mut distances: Vec<i32> = army
                .iter()
                .map(|uid| g.wdist(g.units[uid].pos, prior.pos))
                .collect();
            distances.sort_unstable();
            distances
                .get(distances.len() / 2)
                .is_some_and(|median| *median >= 2 * DOMINATION_FIRST_CAPTURE_MARCH)
        };
        let visible = g.player_vision_frame(pid);
        g.cities
            .values()
            .filter(|city| {
                city.owner == prior.owner
                    && city.id != prior_id
                    && if prior_wall_max > 0 {
                        city.wall_hp > 0
                    } else {
                        city.wall_hp <= 0
                    }
                    && g.sees(&visible, city.pos)
                    && !self.capture_stood_down_holds(g, city.id)
                    && !Self::should_defer_city_capture(g, pid, city.id)
            })
            .filter_map(|city| {
                let distance = nearest(city.pos)?;
                let value = self.campaign_city_value(g, pid, city, strategy);
                (distance <= DOMINATION_FIRST_CAPTURE_MARCH
                    && prior_distance - distance >= STALE_DOMINATION_MARCH_GAIN
                    && (march_stale || value + STALE_DOMINATION_VALUE_GAIN < prior_value))
                    .then_some((value, distance, city.id))
            })
            .min_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then(left.1.cmp(&right.1))
                    .then(left.2.cmp(&right.2))
            })
            .map(|(_, _, city)| city)
    }

    /// The ordinary war-opening gate uses this distance from a home city to
    /// its first objective. Target selection must use the same gate or it can
    /// keep naming a rival that diplomacy cannot attack.
    pub(super) fn city_within_declaration_range(g: &Game, pid: usize, objective: Pos) -> bool {
        g.player_city_ids(pid)
            .iter()
            .any(|city| g.wdist(g.cities[city].pos, objective) <= 18)
    }

    /// Whether `city` is the capital whose capture completes Domination,
    /// within [`FINISHING_CAPITAL_MARCH`] of a city of ours, while we hold
    /// [`FINISHING_CAPITAL_POWER`] times `owner`'s power. A border town first
    /// is a forward base for a long war; for the last capital, against an
    /// owner already outgunned, it is only turns lost. Live King
    /// civvis-20261004T083931Z (game 50) held two of three capitals at turn
    /// 201 and declared on Hungary at 218, at 3,889 power against 1,563, with
    /// Eger, four tiles from Porto, as its first objective; Buda, the last
    /// capital, stood nine tiles out.
    pub(super) fn finishing_capital_in_reach(
        g: &Game,
        pid: usize,
        owner: usize,
        city: u32,
    ) -> bool {
        let Some(capital) = g.cities.get(&city) else {
            return false;
        };
        Self::capture_completes_domination(g, pid, city)
            && g.military_power(pid) >= FINISHING_CAPITAL_POWER * g.military_power(owner).max(1.0)
            && g.player_city_ids(pid)
                .iter()
                .any(|ours| g.wdist(g.cities[ours].pos, capital.pos) <= FINISHING_CAPITAL_MARCH)
    }

    fn city_within_first_capture_march(g: &Game, pid: usize, objective: Pos) -> bool {
        g.player_city_ids(pid)
            .iter()
            .any(|city| g.wdist(g.cities[city].pos, objective) <= DOMINATION_FIRST_CAPTURE_MARCH)
    }

    /// Whether the Conquest campaign's fallback ranking may name a city-state.
    /// Always, except for an assigned Domination seat with
    /// `domination-ignores-city-states` on: its victory counts foreign
    /// original capitals, and a city-state war it opens becomes the plan's
    /// front (`wartime_rivals`) until it ends, so the army that should be
    /// marching on a capital besieges a city worth nothing to the lane.
    pub(super) fn conquest_campaign_considers_city_states(&self, g: &Game) -> bool {
        !(self.domination_ignores_city_states
            && self.active_victory_target(g) == Some(VictoryTarget::Domination))
    }
}
