//! Which of the rival's cities the campaign takes first.

use super::*;
use crate::ai::advanced::air_surge::AirSurgeCoverage;
use crate::game::City;

/// The cities that ask to be the objective, one field to a reason.
struct Siege {
    /// The city a running war is already aimed at.
    committed: Option<u32>,
    /// The capital whose capture ends the game.
    finishing_capital: Option<u32>,
    /// An unwalled city within a land taker's reach.
    open_foothold: Option<u32>,
    /// A city far nearer to the army than the committed one.
    nearer: Option<u32>,
    /// The finishing capital our guns cannot breach, the city they can, and
    /// what they read.
    capital_yield: Option<(u32, u32, siege_production::BreakerMatch)>,
    /// The best city on a fresh look.
    ranked: Option<u32>,
}

impl Siege {
    fn city(&self) -> Option<u32> {
        self.finishing_capital
            .or(self.open_foothold)
            .or(self.nearer)
            .or(self.capital_yield.as_ref().map(|(_, city, _)| *city))
            .or(self.committed)
            .or(self.ranked)
    }
}

impl AdvancedAi {
    /// The campaign's rival, which an open city elsewhere may change, and its
    /// first objective.
    pub(super) fn objective(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        posture: &Posture,
        front: &Front,
    ) -> (Option<usize>, Option<u32>) {
        // See `diplomatic_contender_to_eliminate`.
        if let Some(rival) = front
            .rival
            .filter(|rival| self.diplomatic_contender_to_eliminate(g, pid) == Some(*rival))
        {
            think!(self.journal(), Strategy, Strategy,
                   "Eliminating {}", g.players[rival].civ;
                   "{} Diplomatic Victory points that only its elimination takes off the board; {:.0} power against their {:.0}",
                   g.players[rival].dvp, g.military_power(pid), g.military_power(rival));
        }
        let siege = self.siege(g, pid, field, claims, posture.strategy, front);
        let (mut rival, mut city) = (front.rival, siege.city());
        // `score-seat-takes-what-pays`: the paying city is the objective of
        // the Conquest plan it chose, unless a home emergency or the
        // finishing capital holds the plan. `None` with the gene off.
        if let Some(take) = claims.score_take.as_ref().filter(|_| {
            posture.takes_the_paying_city()
                && claims.emergency.is_none()
                && siege.finishing_capital.is_none()
        }) {
            (rival, city) = (Some(take.rival), Some(take.city));
        }
        // `open-city-is-the-objective`: at war for any reason, an open city
        // our takers would take within a few turns is the objective, unless a
        // home emergency, the finishing capital or a war already running on
        // another rival's urgent clock holds the plan. A counter still at
        // peace waits the few turns. `None` with the gene off. See
        // `advanced/open_city_objective.rs`.
        let open_city = self.open_city_objective(g, pid, city, |rival| {
            claims.emergency.is_some()
                || siege.finishing_capital.is_some()
                || claims.denial.is_some_and(|(urgent, _)| {
                    urgent != rival
                        && g.is_at_war(pid, urgent)
                        && self.urgent_victory_threat(g, urgent)
                })
        });
        if let Some(take) = &open_city {
            (rival, city) = (Some(take.rival), Some(take.city));
        }
        // A final war aims at the nearest rival city, whichever race the
        // ranking above would still be countering. See `last_civ_standing`.
        if let Some((last, nearest)) = self.final_war_objective(g, pid) {
            (rival, city) = (Some(last), Some(nearest));
        }
        let fought = rival.filter(|rival| g.is_at_war(pid, *rival) && claims.emergency.is_none());
        if let Some(enemy) = fought.filter(|_| self.aims_within_the_wing(g, pid)) {
            let coverage = AirSurgeCoverage::planning(g, pid);
            let aimed = city.and_then(|cid| g.cities.get(&cid));
            if !aimed.is_some_and(|city| coverage.reaches(g, city.pos)) {
                let reached = self.best_campaign_city(g, pid, posture.strategy, |city| {
                    city.owner == enemy
                        && g.players[pid].explored.contains(&city.pos)
                        && coverage.reaches(g, city.pos)
                });
                city = reached.or(city);
            }
        }
        if let Some(fist) = self.fist_objective().and_then(|cid| g.cities.get(&cid)) {
            if rival == Some(fist.owner) && claims.emergency.is_none() {
                city = Some(fist.id);
            }
        }
        self.journal_siege(g, &siege, city, open_city.is_some());
        self.journal_campaign(g, pid, field, rival, city);
        (rival, city)
    }

    /// The city worth most to the campaign among those `keep` keeps.
    fn best_campaign_city(
        &self,
        g: &Game,
        pid: usize,
        strategy: GrandStrategy,
        keep: impl Fn(&City) -> bool,
    ) -> Option<u32> {
        let kept = g.cities.values().filter(|city| keep(city));
        self.cheapest_campaign_city(g, pid, strategy, kept)
    }

    fn siege(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
        front: &Front,
    ) -> Siege {
        let committed = self.committed_city(g, pid, claims, front);
        // A live column should not march away from a city it has nearly
        // opened. The converse matters too: on the King Babylon front the
        // army had stripped an unwalled Karkar to 172 HP with a man-at-arms
        // two tiles away, yet its old order still pointed to fully walled
        // Malgium. On the King Japan front Kyoto finished Walls while Nagoya
        // was still open with a healthy chariot three tiles away. An open
        // foothold can close before it takes damage. Permit one narrow
        // change of objective while the old siege has not breached anything
        // and a land taker can reach a visibly weaker, unwalled city. Once
        // selected, the ordinary commitment keeps that foothold as its goal.
        let open_foothold =
            committed.and_then(|prior| self.capture_opportunity_city(g, pid, prior, strategy));
        let nearer = committed
            .filter(|_| open_foothold.is_none())
            .and_then(|prior| self.stale_domination_objective_city(g, pid, prior, strategy));
        // See `domination_finish_front`: the city that completes Domination
        // outranks a committed objective the siege has not yet damaged (a
        // damaged one still finishes) and every swap. Game 135 stayed
        // "committed" to Ratumacos, Divodurum and Córdoba from turn 193 to 211
        // beside Madrid, the last capital it needed.
        let finishing_capital = self
            .domination_finish_front(g, pid)
            // `launched-racer-yields-the-capital`: the launched racer's
            // finishing capital is the objective at peace too. `None` with
            // the gene off. See `advanced/launched_racer.rs`.
            .or_else(|| self.launched_racer_finish(g, pid))
            .filter(|(owner, _)| front.rival == Some(*owner))
            .map(|(_, capital)| capital)
            .filter(|capital| {
                committed.is_none_or(|committed| {
                    committed == *capital
                        || g.cities
                            .get(&committed)
                            .is_none_or(|city| city.hp >= CITY_MAX_HP)
                })
            });
        // `unbreachable-capital-yields-the-front`: a finishing capital our
        // land guns cannot breach yields to the same owner's city they can.
        // `None` with the gene off. See
        // `advanced/unbreachable_capital_yields_the_front.rs`.
        let capital_yield = finishing_capital.and_then(|capital| {
            self.unbreachable_capital_alternative(g, pid, capital, committed, strategy)
                .map(|(city, reading)| (capital, city, reading))
        });
        Siege {
            committed,
            finishing_capital: finishing_capital.filter(|_| capital_yield.is_none()),
            open_foothold,
            nearer,
            capital_yield,
            ranked: self.standing_ranked_city(g, pid, field, claims, strategy, front),
        }
    }

    /// A campaign objective is a commitment, not a continuously refreshed
    /// preference. The city scorer rightly ranks a fresh objective
    /// when a war opens and after a capture, but its distance and fog terms
    /// also change while an army is marching. Re-ranking that city every
    /// five turns made a superior force walk Batumi -> Tbilisi -> Kutaisi
    /// without firing enough shots to take any of them. Keep the existing
    /// foreign objective through an active major war while it is still
    /// enemy-owned. A home emergency deliberately remains a hard override;
    /// a city-state is excluded because its diplomacy has its own reclaim
    /// path rather than a major-war capture campaign.
    fn committed_city(&self, g: &Game, pid: usize, claims: &Claims, front: &Front) -> Option<u32> {
        if !self.siege_commitment || claims.emergency.is_some() {
            return None;
        }
        let rival = front.rival.filter(|rival| {
            g.is_at_war(pid, *rival) && g.players.get(*rival).is_some_and(|p| p.is_major())
        })?;
        self.plan
            .as_ref()
            .filter(|prior| prior.target_player == Some(rival))
            .and_then(|prior| prior.target_city)
            .filter(|city| g.cities.get(city).is_some_and(|city| city.owner == rival))
            // A failed capture's explicit stand-down outranks a
            // cached siege objective until the cooldown expires.
            .filter(|city| !self.capture_stood_down_holds(g, *city))
    }

    /// `capture-go-or-stand-down`: a city the ledger stood down is not
    /// ranked again until the stand-down expires; the next-best city of the
    /// same rival takes its place. A home emergency is never stood down.
    fn standing_ranked_city(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
        front: &Front,
    ) -> Option<u32> {
        if let Some(emergency) = claims.emergency {
            return Some(emergency.city);
        }
        let ranked = self.ranked_city(g, pid, field, claims, strategy, front);
        if !self.capture_stand_down_on() {
            return ranked;
        }
        ranked
            .filter(|city| !self.capture_stood_down_holds(g, *city))
            .or_else(|| {
                let rival = front.rival?;
                self.best_campaign_city(g, pid, strategy, |city| {
                    city.owner == rival && !self.capture_stood_down_holds(g, city.id)
                })
            })
    }

    /// The ladder: the first reason that names one of the rival's cities.
    fn ranked_city(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
        front: &Front,
    ) -> Option<u32> {
        let rival = front.rival?;
        let owned_by_rival = |(owner, city): (usize, u32)| (owner == rival).then_some(city);
        // The capital that ends the game, against an owner we are already
        // fighting, is the objective. See `domination_finish_at_war`.
        claims
            .domination_finish
            .filter(|_| g.is_at_war(pid, rival))
            .and_then(owned_by_rival)
            // See `elimination_objective_city`: elimination takes every city,
            // so the nearest comes first, not the capital.
            .or_else(|| {
                (self.diplomatic_contender_to_eliminate(g, pid) == Some(rival))
                    .then(|| self.elimination_objective_city(g, pid, rival))
                    .flatten()
            })
            // `racer-blocker-declares`: the blocker's city on the land road
            // to the racer, not its far capital. `None` with the gene off.
            // See `advanced/silent_counter.rs`.
            .or_else(|| {
                self.racer_blocker_objective(g, pid)
                    .and_then(owned_by_rival)
            })
            .or_else(|| self.denying_or_first_city(g, pid, field, claims, strategy, rival))
            .or_else(|| {
                (front.frontier == Some(rival))
                    .then(|| self.frontier_city(g, pid, rival))
                    .flatten()
            })
            .or_else(|| self.conversion_campaign_target(g, pid, front.rival))
            // `city_campaign`: the plan's first city still in the rival's
            // hands. See `advanced/city_campaign.rs`.
            .or_else(|| self.campaign_objective_city(g, pid, front.rival))
            .or_else(|| {
                let capital = if self.domination_capital_focus {
                    self.domination_capital_target_for(g, pid, front.rival)
                } else {
                    front.capital
                };
                capital.and_then(owned_by_rival)
            })
            .or_else(|| self.best_campaign_city(g, pid, strategy, |city| city.owner == rival))
    }

    /// The city whose loss slows the race being denied, or the one a
    /// Domination army can reach first.
    ///
    /// A Domination army needs a first foothold it can reach in this war,
    /// even when an urgent religious counter selected a founder's distant
    /// Holy Site. The direct infrastructure target remains first for
    /// Science and Culture.
    fn denying_or_first_city(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
        rival: usize,
    ) -> Option<u32> {
        let first = || {
            (matches!(strategy, GrandStrategy::Conquest | GrandStrategy::Expansion)
                && field.active_victory_target == Some(VictoryTarget::Domination)
                && !field.at_war()
                && !g.players[rival].is_minor)
                .then(|| self.first_domination_city(g, pid, rival))
                .flatten()
        };
        let denied = claims
            .denial
            .filter(|denial| *denial == (rival, GrandStrategy::Conquest))
            .and_then(|_| self.denying_city(g, pid, claims, rival));
        match denied {
            Some((city, GrandStrategy::Religion))
                if !Self::city_within_first_capture_march(g, pid, g.cities[&city].pos) =>
            {
                first().or(Some(city))
            }
            Some((city, _)) => Some(city),
            None => first(),
        }
    }

    /// The city that carries `rival`'s race, and the race.
    fn denying_city(
        &self,
        g: &Game,
        pid: usize,
        claims: &Claims,
        rival: usize,
    ) -> Option<(u32, GrandStrategy)> {
        let pressure =
            self.rival_victory_pressure_with_culture(g, rival, claims.culture_pressure(rival));
        let race = pressure.strategy;
        self.victory_suppression_city(g, pid, rival, pressure)
            .map(|city| (city, race))
            .or_else(|| {
                // A launch chain another lane outreads still has a
                // Spaceport to take.
                let launches = VictoryFocus {
                    strategy: GrandStrategy::Science,
                    progress: Self::science_launch_progress(g, rival),
                };
                (race != GrandStrategy::Science)
                    .then(|| self.victory_suppression_city(g, pid, rival, launches))
                    .flatten()
                    .map(|city| (city, GrandStrategy::Science))
            })
    }

    /// The first capture of a Domination war still to be declared.
    fn first_domination_city(&self, g: &Game, pid: usize, rival: usize) -> Option<u32> {
        let short_capital = self
            .domination_capital_target_for(g, pid, Some(rival))
            .map(|(_, city)| city)
            .filter(|city| {
                Self::city_within_first_capture_march(g, pid, g.cities[city].pos)
                    || Self::finishing_capital_in_reach(g, pid, rival, *city)
            });
        // A capital at the edge of the first march is not the
        // shortest first capture when it has walls and an open
        // border town lies between us and it. Taking that town
        // moves the siege base forward without abandoning the
        // capital as the campaign's follow-up objective.
        let open_foothold = short_capital
            .filter(|capital| g.cities[capital].wall_hp > 0)
            .and_then(|capital| {
                let capital_pos = g.cities[&capital].pos;
                let ours: Vec<Pos> = g
                    .player_city_ids(pid)
                    .iter()
                    .map(|city| g.cities[city].pos)
                    .collect();
                let capital_distance = ours
                    .iter()
                    .map(|from| g.wdist(*from, capital_pos))
                    .min()
                    .unwrap_or(i32::MAX);
                self.best_campaign_city(g, pid, GrandStrategy::Conquest, |city| {
                    city.owner == rival
                        && city.id != capital
                        && city.wall_hp <= 0
                        && g.wdist(city.pos, capital_pos) <= city_campaign::CAMPAIGN_HOP
                        && ours.iter().any(|from| {
                            let distance = g.wdist(*from, city.pos);
                            distance <= DOMINATION_FIRST_CAPTURE_MARCH
                                && distance.saturating_add(2) <= capital_distance
                        })
                })
            });
        open_foothold.or(short_capital).or_else(|| {
            self.best_campaign_city(g, pid, GrandStrategy::Conquest, |city| {
                city.owner == rival && Self::city_within_first_capture_march(g, pid, city.pos)
            })
        })
    }

    /// The nearest usable objective of the selected frontier is the
    /// first capture. Prefer its capital when it is a short march.
    /// Otherwise take a nearby border city before crossing the whole
    /// declaration range to the capital; the first capture supplies
    /// a forward base for the next siege.
    fn frontier_city(&self, g: &Game, pid: usize, frontier: usize) -> Option<u32> {
        let in_range = |city: &City| Self::city_within_declaration_range(g, pid, city.pos);
        let capital = self
            .domination_capital_target_for(g, pid, Some(frontier))
            .map(|(_, city)| city)
            .filter(|city| in_range(&g.cities[city]));
        // `strategic-deposit-prey`: a city holding the strategic
        // deposit the army lacks is worth the longer march; the
        // campaign value still prices its distance.
        let short_march = |city: &City| {
            Self::city_within_first_capture_march(g, pid, city.pos)
                || self.strategic_deposit_prey_value(g, pid, city, GrandStrategy::Conquest) > 0.0
        };
        let best = |nearby_only: bool| {
            self.best_campaign_city(g, pid, GrandStrategy::Conquest, |city| {
                city.owner == frontier && in_range(city) && (!nearby_only || short_march(city))
            })
        };
        capital
            .filter(|city| short_march(&g.cities[city]))
            .or_else(|| best(true))
            .or(capital)
            .or_else(|| best(false))
    }

    /// Why the army marches on `city` when it is not simply the best ranked.
    fn journal_siege(&self, g: &Game, siege: &Siege, city: Option<u32>, open_city: bool) {
        if let Some(capital) = siege
            .finishing_capital
            .filter(|capital| siege.committed != Some(*capital))
        {
            let capital = &g.cities[&capital];
            think!(self.journal(), Strategy, Strategy,
                   "Campaign holds on {}", capital.name;
                   "its capture completes Domination; no committed siege, swap or second front outranks it";
                   capital.pos);
        }
        if let Some((capital, instead, reading)) = &siege.capital_yield {
            if city == Some(*instead) {
                self.journal_capital_yield(g, *capital, *instead, reading);
            }
        }
        if open_city {
            return;
        }
        let moved = siege.capital_yield.is_some()
            || siege.finishing_capital.is_some()
            || siege.open_foothold.is_some()
            || siege.nearer.is_some();
        if let Some(committed) = siege
            .committed
            .filter(|city| !moved && siege.ranked != Some(*city))
        {
            let city = &g.cities[&committed];
            think!(self.journal(), Strategy, Strategy,
                   "Campaign remains aimed at {}", city.name;
                   "the major-war army stays committed until it captures the city or its war target changes";
                   city.pos);
        }
        if let Some(foothold) = siege.open_foothold {
            let city = &g.cities[&foothold];
            think!(self.journal(), Strategy, Strategy,
                   "Campaign seizes open foothold {}", city.name;
                   "an unbreached prior objective yields to a weaker unwalled city with a land taker nearby";
                   city.pos);
        }
        if let Some(nearer) = siege.nearer {
            let city = &g.cities[&nearer];
            think!(self.journal(), Strategy, Strategy,
                   "Campaign abandons a distant untouched city for {}", city.name;
                   "a land force is within a short march of this cheaper objective, while none reached the old siege";
                   city.pos);
        }
    }

    fn journal_campaign(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        rival: Option<usize>,
        city: Option<u32>,
    ) {
        if !self.journal().wants(crate::reasoning::Level::Strategy) {
            return;
        }
        let Some(rival) = rival.and_then(|id| g.players.get(id)) else {
            think!(self.journal(), Strategy, Strategy, "No campaign target";
                   "no rival is both reachable and worth opening against");
            return;
        };
        let objective = city
            .and_then(|id| g.cities.get(&id))
            .map(|city| format!("first objective {}", city.name))
            .unwrap_or_else(|| "no city objective yet".to_string());
        let at_war_now = if g.is_at_war(pid, rival.id) {
            "already at war"
        } else if !field.at_war() {
            "not yet at war"
        } else {
            "a second front beside the wars already running"
        };
        think!(self.journal(), Strategy, Strategy,
               "Campaign aimed at {}", rival.civ;
               "{at_war_now}; {objective}");
    }
}
