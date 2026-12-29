//! At the first two transitions, conserve the purchase budget when
//! loyalty is safe. A Heroic recovery can repay a quiet Dark Age. Near
//! a border, crossing into Normal can be worth the cost by itself.
use super::{Action, Game, Order};
use civvis::game::ActionFamilies;
use civvis::name::Name;
use civvis::shared_sort::SharedSort;

fn closing_target(v: &Game, pid: usize) -> Option<i64> {
    let p = &v.players[pid];
    let end = v.world_era_countdown_end?;
    if !(v.turn..=v.turn + 2).contains(&end) || end >= v.max_turns {
        return None;
    }
    let golden = p.golden_age_threshold;
    let normal = p.normal_age_threshold;
    if p.era_score >= golden {
        return None;
    }
    let risk = v.at_war_with_a_major(pid)
        || v.player_city_ids(pid)
            .iter()
            .any(|id| v.cities[id].loyalty < 85.);
    if p.era_score < normal && risk && normal - p.era_score <= 3 {
        Some(normal)
    } else if golden - p.era_score <= 3 {
        Some(golden)
    } else {
        None
    }
}

fn patronage(v: &Game, pid: usize, target: i64) -> Option<Order> {
    let p = &v.players[pid];
    let heroic = p.age == "dark" && target == p.golden_age_threshold;
    let reserve = if v.at_war_with_a_major(pid) {
        160.
    } else {
        80.
    };
    let mut offers = Vec::new();
    for action in v.legal_actions_within(pid, ActionFamilies::EMPIRE) {
        let Action::PatronizeGreatPerson { kind, currency } = &action else {
            continue;
        };
        let Some(cost) = v.great_person_patronage_price(pid, kind, currency) else {
            continue;
        };
        let funds = match currency.as_str() {
            "gold" => p.gold - reserve,
            "faith" if p.religion.is_none() => p.faith - 80.,
            _ => continue,
        };
        // Standard gold patronage already starts above 200 even one
        // point short. Keep scarce Faith for the next civilian wave.
        let value = if currency == "faith" {
            cost * 1.5
        } else {
            cost
        };
        if cost > funds || value > if heroic { 400. } else { 280. } {
            continue;
        }
        offers.push((value, action));
    }
    offers.sort_by_shared(|a, b| a.0.total_cmp(&b.0));
    for (_, offer) in offers.into_iter().take(3) {
        // Only check the guaranteed immediate threshold on the redacted
        // planning board. Ignore all effects beyond the score of the offer.
        let mut trial = v.speculative_clone();
        if trial.apply(pid, &offer).is_ok() && trial.players[pid].era_score >= target {
            return Some(Order::new(
                offer,
                if heroic {
                    "reach_heroic"
                } else if target == p.normal_age_threshold {
                    "hold_border_age"
                } else {
                    "reach_golden"
                },
            ));
        }
    }
    None
}

fn dedication(v: &Game, pid: usize) -> Option<Order> {
    let p = &v.players[pid];
    let options = v.available_dedications(pid);
    if options.len() <= p.dedication_choices || p.dedication_choices == 0 {
        return None;
    }
    let cities = v.player_city_ids(pid);
    let queued = cities
        .iter()
        .filter(|id| {
            matches!(
                v.cities[*id].queue.first(),
                Some(civvis::game::Item::District { .. })
            )
        })
        .count();
    let grade = |dedication: Name| {
        let value = v.projected_dedication_score(pid, dedication.as_str()) as f64;
        // Each type's trigger count last era is already observed.
        let planned = if dedication == "monumentality" {
            queued as f64
        } else {
            0.
        };
        value + planned
    };
    let best = options
        .iter()
        .max_by(|&&a, &&b| grade(a).total_cmp(&grade(b)))?;
    if grade(*best) <= 0. {
        return None;
    }
    Some(Order::new(
        Action::ChooseDedication { dedication: *best },
        "build_score",
    ))
}

// A rival's history of firsts is private. A tie at three can therefore
// look like an untouched city-state on the planning copy. If a known
// rival already has three, discount just the speculative world first.
// Breaking a levy or making other progress can still earn points.
fn envoy_score(v: &Game, trial: &Game, pid: usize, minor: usize) -> i64 {
    let score = trial.players[pid].era_score;
    let challenged = v.players.iter().any(|rival| {
        rival.id != pid
            && rival.is_major()
            && v.has_met(pid, rival.id)
            && v.envoys_at(rival.id, minor) >= 3
    });
    if !challenged {
        return score;
    }
    let first = "MOMENT_PLAYER_GAVE_ENVOY_BECAME_SUZERAIN_FIRST_IN_WORLD";
    let key = format!("historic_moment_awards:{first}");
    if trial.players[pid].counters.get(&key) > v.players[pid].counters.get(&key) {
        return score - v.rules.historic_moments[first].era_score;
    }
    score
}

// A public Envoy race and a Great Person already earned cost no
// emergency gold. A player can still be beaten to either opportunity.
// Assess each on our own board and leave the host to settle the order.
fn free_point(v: &Game, pid: usize, target: i64) -> Option<Order> {
    let p = &v.players[pid];
    for action in v.legal_actions_within(pid, ActionFamilies::EMPIRE) {
        let kind = match action {
            Action::SendEnvoy { player }
                if p.envoys_free > 0
                    && v.has_met(pid, player)
                    && !v.is_at_war(pid, player)
                    && v.envoys_at(pid, player) >= 1
                    && v.suzerain_of(player) != Some(pid) =>
            {
                "era_envoy"
            }
            Action::RecruitGreatPerson { .. } => "era_recruit",
            _ => continue,
        };
        let mut trial = v.speculative_clone();
        if trial.apply(pid, &action).is_err() {
            continue;
        }
        let score = match action {
            Action::SendEnvoy { player } => envoy_score(v, &trial, pid, player),
            _ => trial.players[pid].era_score,
        };
        if score >= target {
            return Some(Order::new(action, kind));
        }
    }
    None
}

// In BBG 7.5.1 the Exodus key selects Drums of War (Other_XP1_or_XP2.sql
// lines 89–155). The measured Production gain already includes the current
// training queues and Encampments. Value it more under immediate pressure,
// without assuming future kills, new recruits or a religious bonus.
fn drums_value(v: &Game, pid: usize, production: f64) -> f64 {
    if production <= 0. || !v.at_war_with_a_major(pid) {
        return production;
    }
    let threatened = v.units.values().any(|u| {
        v.players[u.owner].is_major()
            && v.is_at_war(pid, u.owner)
            && v.rules.units[u.kind].class == "military"
            && v.player_can_see(pid, u.pos)
            && v.attack_reach(u.id)
                .into_iter()
                .any(|pos| v.city_at(pos).is_some_and(|id| v.cities[&id].owner == pid))
    });
    if threatened {
        1.5 * production
    } else {
        production
    }
}

// Use today's actual Empire yield reading to compare dedications, plus
// near-term civilian buying power. Count only the *change* in income.
// Heroic players can fill several choices without leaving the menu.
fn compare(v: &Game, pid: usize) -> Option<Order> {
    let p = &v.players[pid];
    let immediate = v.empire_reading(pid);
    let civilians = v
        .player_unit_ids(pid)
        .iter()
        .filter(|uid| v.units[*uid].kind == "builder")
        .count();
    let faith = p.faith + 10. * immediate.faith;
    let cities = v.player_city_ids(pid);
    let queued = cities
        .iter()
        .filter(|id| {
            matches!(
                v.cities[*id].queue.first(),
                Some(civvis::game::Item::District { .. })
            )
        })
        .count();
    let trade = cities
        .iter()
        .filter(|id| {
            let city = &v.cities[*id];
            v.city_has_district_family(city, civvis::name!("harbor"))
                || v.city_has_district_family(city, civvis::name!("commercial_hub"))
        })
        .count();
    let slots = cities
        .iter()
        .map(|id| v.city_specialty_district_count(&v.cities[id]))
        .sum::<usize>();
    let mut best = None;
    let mut high = f64::NEG_INFINITY;
    for choice in v.available_dedications(pid) {
        let mut trial = v.speculative_clone();
        let act = Action::ChooseDedication { dedication: choice };
        if trial.apply(pid, &act).is_err() {
            continue;
        }
        let gain = trial.empire_reading(pid).minus(&immediate);
        let income = gain.culture + 1.05 * gain.science + 0.3 * gain.gold + 0.5 * gain.faith;
        let value = match choice.as_str() {
            "monumentality" => {
                let purchases = 1.
                    + 0.75 * civilians as f64
                    + (faith / 37.).min(24.)
                    + if p.gold > 180. { 2. } else { 0. };
                income + purchases
            }
            "free_inquiry" => income + (2. + trade as f64 * 1.5),
            "pen_brush_and_voice" => income + (2. + (slots + queued) as f64 * 0.75),
            "exodus_of_the_evangelists" if v.base_ruleset.uses_bbg() => {
                drums_value(v, pid, gain.production)
            }
            "exodus_of_the_evangelists" if p.religion.is_some() => {
                income
                    + if v.victory_races(pid, 0).religious >= 30. {
                        30.
                    } else {
                        4.
                    }
            }
            _ => income,
        };
        if value > high {
            high = value;
            best = Some(Order::new(act, "price_dedication"));
        }
    }
    best
}

pub(super) fn window(v: &Game, pid: usize) -> Vec<Order> {
    if v.world_era > 2 {
        return vec![];
    }
    let p = &v.players[pid];
    if p.dedication_choices == 0 {
        if v.world_era < 2 {
            if let Some(goal) = closing_target(v, pid) {
                return free_point(v, pid, goal)
                    .or_else(|| patronage(v, pid, goal))
                    .into_iter()
                    .collect();
            }
        }
        return Vec::new();
    }
    if !matches!(p.age.as_str(), "heroic" | "golden") {
        return dedication(v, pid).into_iter().collect();
    }
    let mut trial = v.speculative_clone();
    let mut plan = Vec::new();
    for _ in 0..p.dedication_choices {
        let Some(proposal) = compare(&trial, pid) else {
            break;
        };
        if trial.apply(pid, &proposal.action).is_err() {
            break;
        }
        plan.push(proposal);
    }
    plan
}

#[cfg(test)]
mod tests;
