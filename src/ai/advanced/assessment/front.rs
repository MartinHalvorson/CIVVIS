//! Which rival the campaign is aimed at.

use super::*;

impl AdvancedAi {
    pub(super) fn front(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
    ) -> Front {
        let mut front = Front {
            capital: self.domination_capital_target(g, pid),
            frontier: self.domination_frontier(g, pid, field, claims, strategy),
            rival: None,
        };
        front.rival = self.campaign_rival(g, pid, field, claims, strategy, &front);
        front
    }

    /// A Domination plan that names a distant, weak empire cannot start
    /// its war while a nearer rival has a city inside the declaration
    /// range. Keep the army on an actionable frontier until it can open
    /// that front. Forced targets, urgent denial, and an active war retain
    /// their precedence below.
    fn domination_frontier(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
    ) -> Option<usize> {
        if strategy != GrandStrategy::Conquest
            || field.active_victory_target != Some(VictoryTarget::Domination)
            || field.at_war()
        {
            return None;
        }
        let near = field.major_rivals.iter().copied().filter(|rival| {
            self.may_be_campaigned_against(g, pid, *rival)
                && g.player_city_ids(*rival)
                    .iter()
                    .any(|city| Self::city_within_declaration_range(g, pid, g.cities[city].pos))
        });
        least_by(near, |rival| {
            self.campaign_target_value_with_culture(g, pid, rival, claims.culture_pressure(rival))
        })
    }

    /// `war-policy-via-board`: a rival whose nearest city's Siege bill is over
    /// the whole roster is no target (every rival passes with the gene off).
    /// See `advanced/war_policy.rs`.
    fn may_be_campaigned_against(&self, g: &Game, pid: usize, rival: usize) -> bool {
        self.campaign_target_legal(g, pid, rival) && self.war_policy_target_feasible(g, pid, rival)
    }

    fn campaign_rival(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
        front: &Front,
    ) -> Option<usize> {
        if let Some(emergency) = claims.emergency {
            return Some(emergency.target);
        }
        let forced = self.forced_target_player.filter(|target| {
            g.players.get(*target).is_some_and(|player| player.alive)
                && self.campaign_target_legal(g, pid, *target)
        });
        if strategy == GrandStrategy::Conquest && forced.is_none() {
            if let Some((rival, _)) = claims.domination_finish {
                return Some(rival);
            }
        }
        // Finish wars already in progress before selecting the next major
        // rival. In particular, this gives hostile city-states an explicit
        // city objective that the force-group planner can actually consume.
        if field.at_war() {
            let fist = self.fist_objective().and_then(|cid| g.cities.get(&cid)).map(|city| city.owner);
            if let Some(rival) = fist.filter(|&owner| owner != pid && g.is_at_war(pid, owner)) {
                return Some(rival);
            }
            return self.warring_rival(g, pid, field, claims);
        }
        // `capital-prey-opens-a-front-2`: at peace too, a collapsed
        // rival's original capital in reach is the campaign's first front.
        if self.forced_target_player.is_none() && self.capital_prey_opens_a_front_2 {
            if let (Some(prey), _) = self.capital_prey_beside_the_front(g, pid, None) {
                return Some(prey);
            }
        }
        let forced = forced.or_else(|| self.victim_to_march_on(g, pid));
        forced.or_else(|| self.next_rival(g, pid, field, claims, strategy, front))
    }

    /// Whom to fight while at peace with everyone.
    fn next_rival(
        &self,
        g: &Game,
        pid: usize,
        field: &Field,
        claims: &Claims,
        strategy: GrandStrategy,
        front: &Front,
    ) -> Option<usize> {
        let domination = || front.frontier.or(front.capital.map(|(owner, _)| owner));
        // See `diplomatic_contender_at_peace`: ahead of the
        // denial counter's own pick.
        self.diplomatic_contender_at_peace(g, pid)
            .or_else(|| {
                claims
                    .denial
                    .map(|(rival, _)| rival)
                    .filter(|rival| self.campaign_target_legal(g, pid, *rival))
            })
            // See `racer_blocker_front` (`racer-blocker-declares`).
            .or_else(|| self.racer_blocker_front(g, pid))
            // `war-target-prices-the-walls`: behind every counter,
            // contender and the Science leader, the elective
            // capital pick below yields to a capital our fielded
            // guns take sooner. See `advanced/war_target_walls.rs`.
            .or_else(|| {
                self.war_target_prices_the_walls
                    .then(|| self.wall_priced_war_target(g, pid, domination()))
                    .flatten()
            })
            .or_else(domination)
            .or_else(|| {
                self.campaign_target(g, pid)
                    .filter(|rival| self.war_policy_target_feasible(g, pid, *rival))
            })
            .or_else(|| {
                let city_states = (strategy == GrandStrategy::Conquest
                    && self.conquest_campaign_considers_city_states(g))
                .then(|| g.players.iter().filter(|player| player.is_minor))
                .into_iter()
                .flatten()
                .map(|player| player.id);
                let rivals = field
                    .major_rivals
                    .iter()
                    .copied()
                    .chain(city_states)
                    .filter(|rival| self.may_be_campaigned_against(g, pid, *rival));
                least_by(rivals, |rival| {
                    let culture = claims.culture_pressure(rival);
                    self.campaign_target_value_with_culture(g, pid, rival, culture)
                })
            })
    }

    /// Which of the wars already running comes first.
    fn warring_rival(&self, g: &Game, pid: usize, field: &Field, claims: &Claims) -> Option<usize> {
        // A suzerained city-state joins its major's war, but it is not a
        // reason to abandon the weaker major city the campaign was staged
        // to capture. Only make a city-state the primary front when there
        // is no living major war left to finish.
        let active_fronts = if field.wartime_majors.is_empty() {
            &field.wartime_rivals
        } else {
            &field.wartime_majors
        };
        let is_active = |rival: &usize| active_fronts.contains(rival);
        // See `domination_finish_front`: the war that ends the game first,
        // under any grand strategy.
        self.domination_finish_front(g, pid)
            .map(|(owner, _)| owner)
            .filter(is_active)
            // See `diplomatic_contender_to_eliminate`: ahead of a second
            // front and of the capital hop.
            .or_else(|| {
                self.diplomatic_contender_to_eliminate(g, pid)
                    .filter(is_active)
            })
            // `city_campaign`: the war the plan opened stays the front
            // while it is being fought. See `advanced/city_campaign.rs`.
            .or_else(|| self.campaign_target(g, pid).filter(is_active))
            .or_else(|| {
                least_by(active_fronts.iter().copied(), |rival| {
                    let culture = claims.culture_pressure(rival);
                    self.rival_value_with_culture(g, pid, rival, culture)
                })
            })
    }
}

/// The rival of least `value`, the lower number first among equals.
fn least_by(rivals: impl Iterator<Item = usize>, value: impl Fn(usize) -> f64) -> Option<usize> {
    rivals
        .map(|rival| (value(rival), rival))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, rival)| rival)
}
