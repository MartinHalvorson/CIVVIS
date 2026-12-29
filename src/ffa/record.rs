//! Record a seat's own opening and the orders that survived simultaneous
//! resolution. None of this observer state is passed to the players.
use super::refusals::has_luxury;
use super::{Game, N};
use civvis::game::Action;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Trace {
    pub samples: Vec<Value>,
    pub field: Vec<Value>,
    pub decisions: Vec<Value>,
    pub towns: Vec<Value>,
    pub payback: Vec<Value>,
    founded: BTreeMap<u32, (u32, civvis::Pos)>,
    pub milestones: BTreeMap<&'static str, u32>,
    pub trades: usize,
    pub swaps: usize,
    builders: BTreeMap<u32, civvis::Pos>,
    approaches: BTreeMap<u32, usize>,
}

impl Trace {
    pub fn observe(&mut self, g: &Game, pid: usize, last: bool) {
        // A new city at turn 47 needs its first check on 57. The regular
        // turn-60 sample would give it three extra turns of growth.
        for (&id, &(founded, pos)) in &self.founded {
            let age = g.turn.saturating_sub(founded);
            if !matches!(age, 10 | 20) {
                continue;
            }
            let held = g.cities.get(&id).filter(|c| c.owner == pid);
            let y = held.map(|c| g.city_yields(c.id)).unwrap_or_default();
            self.payback.push(json!({
                "turn":g.turn, "founded":founded,"age":age,"pos":pos,"held":held.is_some(),
                "pop":held.map_or(0,|c|c.pop),"production":y.production,
                "sci":y.science,"cul":y.culture,"food":y.food,
            }));
        }
        let p = &g.players[pid];
        let ids = g.player_city_ids(pid);
        self.approaches = g
            .pending_deals
            .iter()
            .filter(|deal| deal.to == pid)
            .map(|deal| (deal.id, deal.from))
            .collect();
        let units = g.player_unit_ids(pid);
        self.builders = units
            .iter()
            .filter(|id| g.units[*id].kind == "builder")
            .map(|id| (*id, g.units[id].pos))
            .collect();
        let mut note = |name, done| {
            if done {
                self.milestones.entry(name).or_insert(g.turn);
            }
        };
        for name in [
            "political_philosophy",
            "feudalism",
            "civil_service",
            "divine_right",
        ] {
            note(name, p.civics.iter().any(|c| c == name));
        }
        note(
            "feudalism_inspired",
            p.boosted_civics.iter().any(|k| k == "feudalism"),
        );
        note(
            "feudalism_selected",
            p.civic.as_deref() == Some("feudalism"),
        );
        note("serfdom", p.policies.iter().any(|c| c == "serfdom"));
        for (name, n) in [
            ("city2", 2),
            ("city3", 3),
            ("city5", 5),
            ("city8", 8),
            ("city10", 10),
        ] {
            note(name, ids.len() >= n);
        }
        note("first_route", g.active_routes(pid) > 0);
        note("war", g.at_war_with_a_major(pid));
        note(
            "industrialization",
            p.techs.iter().any(|t| t == "industrialization"),
        );
        if g.turn != 1 && !g.turn.is_multiple_of(10) && !last {
            return;
        }
        if g.turn >= 30 || last {
            self.field.push(field(g, g.turn));
        }
        let yields = g.empire_reading(pid);
        let cities: Vec<_> = ids.iter().map(|id| &g.cities[id]).collect();
        let districts = |kind: &str| {
            cities
                .iter()
                .filter(|c| {
                    c.districts.keys().any(|k| {
                        k == kind
                            || g.rules
                                .districts
                                .get(k)
                                .is_some_and(|d| d.replaces.is_some_and(|q| q == kind))
                    })
                })
                .count()
        };
        let monuments = cities
            .iter()
            .filter(|c| {
                c.buildings.iter().any(|k| {
                    k == "monument"
                        || g.rules
                            .buildings
                            .get(k)
                            .is_some_and(|b| b.replaces.is_some_and(|q| q == "monument"))
                })
            })
            .count();
        let count = |kind: &str| units.iter().filter(|id| g.units[*id].kind == kind).count();
        let others = |test: &dyn Fn(usize) -> bool| (0..N).filter(|&j| j != pid && test(j)).count();
        let combat = g.combat_ledger(pid);
        let mut raw_prod = 0.0;
        for city in &cities {
            let y = g.city_yields(city.id);
            raw_prod += y.production;
            self.towns.push(json!({
                "turn":g.turn,"pos":city.pos,"pop":city.pop,"production":y.production,
                "food":y.food,"sci":y.science,"cul":y.culture,
                "housing":g.city_housing(city),"surplus":g.city_amenity_surplus(city),
                "loyalty":city.loyalty,"building":city.queue.first()
            }));
        }
        let mut sample = json!({
            "turn":g.turn,"alive":p.alive,"cities":cities.len(),"pop":cities.iter().map(|c|c.pop).sum::<i32>(),
            "raw_prod":raw_prod,
            "sci":yields.science,"cul":yields.culture,"faith":yields.faith,"gpt":yields.gold,
            "gold":p.gold,"mil":g.military_power(pid),"techs":p.techs.len(),"civics":p.civics.len(),
            "happy":cities.iter().filter(|c|matches!(g.city_happiness(c),"happy"|"ecstatic")).count(),
            "age":p.age,"era_score":p.era_score,"settlers":count("settler"),"builders":count("builder"),
            "routes":g.active_routes(pid),"cap":g.trade_capacity(pid),"monuments":monuments,
            "ch":districts("commercial_hub"),"harbor":districts("harbor"),"plaza":districts("government_plaza"),
            "campus":districts("campus"),"ts":districts("theater_square"),"iz":districts("industrial_zone"),
            "met":others(&|j|g.has_met(pid,j)),"friends":others(&|j|g.are_friends(pid,j)),
            "at_war":others(&|j|g.is_at_war(pid,j)),"cities_lost":combat.cities.cities_lost.iter().sum::<u32>(),
            "trades":self.trades,"swaps":self.swaps
        });
        let details = json!({
            "luxuries":g.empire_luxuries(pid),"imports":g.bought_luxuries(pid),
            "builder_charges":units.iter().map(|id|&g.units[id]).filter(|u|u.kind=="builder").map(|u|u.charges).sum::<i32>(),
            "world_era":g.world_era,"normal_threshold":p.normal_age_threshold,"golden_threshold":p.golden_age_threshold,
            "dedications":p.dedications,"units_lost_to_majors":(0..N).filter(|&j|j!=pid).map(|j|g.units_lost_to_seat(pid,j)).sum::<u32>(),
            "foreign_tourists":g.foreign_tourists(pid),"domestic_tourists":g.domestic_tourists(pid),
            "tourism":g.tourism_per_turn(pid),"science_progress":g.science_victory_points(pid),
            "dvp":p.dvp
        });
        sample
            .as_object_mut()
            .unwrap()
            .extend(details.as_object().unwrap().clone());
        self.samples.push(sample);
    }

    pub fn committed(&mut self, g: &Game, start: usize, next_id: u32, turn: u32, pid: usize) {
        // Use the founder, including cities another seat took in this same
        // cycle. If a city vanished completely we cannot safely assign any
        // of this cycle's locations by ordinal.
        let expected = g
            .log
            .since(start)
            .filter(|(seat, a)| *seat == pid && matches!(a, Action::FoundCity { .. }))
            .count();
        let mut sites = Vec::new();
        if expected > 0 {
            sites.extend(
                g.cities
                    .values()
                    .filter(|c| c.id >= next_id && c.original_owner == pid)
                    .map(|c| (c.id, c.pos)),
            );
            sites.sort_unstable();
            for &(id, pos) in &sites {
                self.founded.insert(id, (turn, pos));
            }
            if sites.len() != expected {
                sites.clear();
            }
        }
        let mut sites = sites.into_iter();
        let sender = |deal: &u32| {
            self.approaches
                .get(deal)
                .map_or_else(|| "unknown".into(), usize::to_string)
        };
        for (who, action) in g.log.since(start) {
            if let Action::Trade {
                player,
                offer,
                request,
            } = action
            {
                if *who == pid || *player == pid {
                    self.trades += 1;
                    if has_luxury(g, offer) && has_luxury(g, request) {
                        self.swaps += 1;
                    }
                }
                continue;
            }
            if *who != pid {
                continue;
            }
            let (kind, choice) = match action {
                Action::FoundCity { .. } => (
                    "found_city",
                    sites
                        .next()
                        .map_or_else(|| "unknown".into(), |(_, pos)| json!(pos).to_string()),
                ),
                Action::MoveTo { unit, .. } => {
                    // A long movement order may have stopped on an
                    // intermediate tile. Never assume the target was reached.
                    if self.builders.remove(unit).is_some() {
                        if let Some(u) = g.units.get(unit) {
                            self.builders.insert(*unit, u.pos);
                        }
                    }
                    continue;
                }
                Action::Move { unit, to } => {
                    if let Some(pos) = self.builders.get_mut(unit) {
                        *pos = *to;
                    }
                    continue;
                }
                Action::Swap { unit, other } => {
                    // This trace only snapshots builder origins. A swap can
                    // involve a unit we never recorded.
                    self.builders.remove(unit);
                    self.builders.remove(other);
                    continue;
                }
                Action::BuyPlot { city, pos, .. } => {
                    ("buy_plot", format!("{}@{}", json!(pos), location(g, *city)))
                }
                Action::BuyBuilding {
                    city,
                    building,
                    currency,
                } => (
                    "buy_building",
                    format!("{building}/{currency}@{}", location(g, *city)),
                ),
                Action::PatronizeGreatPerson { kind, currency } => {
                    ("patronize", format!("{kind}/{currency}"))
                }
                Action::AssignSpy { city, .. } => ("assign_spy", location(g, *city)),
                Action::SpyMission {
                    mission, target, ..
                } => ("mission", format!("{mission}@{}", json!(target))),
                Action::AcceptDeal { deal } => ("accept", sender(deal)),
                Action::RejectDeal { deal } => ("decline", sender(deal)),
                Action::ProposeDeal {
                    player,
                    peace,
                    friendship,
                    alliance,
                    open_borders,
                    ..
                } => (
                    "propose",
                    format!(
                        "{player}/{}",
                        json!([peace, friendship, alliance, open_borders])
                    ),
                ),
                Action::TransferTrader { city, .. } => ("transfer_trader", location(g, *city)),
                Action::Civic { civic } => ("civic", civic.to_string()),
                Action::Research { tech } => ("research", tech.to_string()),
                Action::Government { government } => ("government", government.to_string()),
                Action::Buy { city, unit, .. } => ("buy", format!("{unit}@{}", location(g, *city))),
                Action::Improve { unit, improvement } => {
                    let pos = self.builders.get(unit).filter(|&&pos| {
                        g.map
                            .get(pos)
                            .is_some_and(|tile| tile.improvement == Some(*improvement))
                            && g.units.get(unit).is_none_or(|u| u.pos == pos)
                    });
                    (
                        "improve",
                        pos.map_or_else(
                            || improvement.to_string(),
                            |pos| format!("{improvement}@{}", json!(pos)),
                        ),
                    )
                }
                Action::ImproveBeside {
                    improvement, pos, ..
                } => ("improve", format!("{improvement}@{}", json!(pos))),
                Action::TradeRoute { city, .. } => ("route", location(g, *city)),
                Action::DeclareWar { player } | Action::DeclareWarWithCasusBelli { player, .. } => {
                    ("declare_war", player.to_string())
                }
                Action::UnslotPolicy { policy } => ("unslot_policy", policy.to_string()),
                Action::SlotPolicy { policy } => ("slot_policy", policy.to_string()),
                Action::ChooseDedication { dedication } => ("dedication", dedication.to_string()),
                Action::ChoosePantheon { belief } => ("pantheon", belief.to_string()),
                Action::PromoteGovernor {
                    governor,
                    promotion,
                } => ("promote_governor", format!("{governor}/{promotion}")),
                Action::AppointGovernor { governor, city } => (
                    "appoint_governor",
                    format!("{governor}@{}", location(g, *city)),
                ),
                Action::Produce { city, item } => {
                    ("produce", format!("{}@{}", json!(item), location(g, *city)))
                }
                _ => continue,
            };
            self.decisions
                .push(json!({"turn":turn,"kind":kind,"choice":choice}));
        }
    }
}

// City ids depend on the number of units built by unrelated players.
// Coordinates stay meaningful across two runs on the same board.
fn location(g: &Game, city: u32) -> String {
    g.cities
        .get(&city)
        .map(|c| json!(c.pos).to_string())
        .unwrap_or_else(|| "lost".to_owned())
}

// Compare both combatants with the uninvolved seats on the same start.
// These are postgame diagnostics. Never install them on a planning board.
pub(super) fn field(g: &Game, turn: u32) -> Value {
    let seats=(0..N).map(|pid|{
        let p=&g.players[pid];
        let cities=g.player_city_ids(pid);
        let yields:BTreeMap<_,_>=g.empire_reading(pid).fields().into_iter().collect();
        let races=g.victory_races(pid,0);
        let wars=(0..N).filter(|&other|pid!=other && g.is_at_war(pid,other)).collect::<Vec<_>>();
        json!({
            "seat":pid,"alive":p.alive,"score":g.score(pid),
            "cities":cities.len(),"pop":cities.iter().map(|id|g.cities[id].pop).sum::<i32>(),
            "raw_prod":cities.iter().map(|id|g.city_yields(*id).production).sum::<f64>(),
            "mil":g.military_power(pid),"gold":p.gold,"faith":p.faith,"yields":yields,
            "techs":p.techs.len(),"civics":p.civics.len(),"age":p.age,"wars":wars,
            "foreign_tourists":g.foreign_tourists(pid),"domestic_tourists":g.domestic_tourists(pid),
            "science_progress":g.science_victory_points(pid),"dvp":p.dvp,
            "culture_target":races.culture_target,"space_speed":races.exoplanet_speed,
            "space_projects":races.science_projects,"space_target":races.exoplanet_distance_target,
            "converted":races.converted_civs,"religious_target":races.religious_target,
            "majority":g.majority_religion_of(pid),"founded_religion":p.religion,
            "held_capitals":races.controlled_capitals,"capital_target":races.capital_target,
        })
    }).collect::<Vec<_>>();
    json!({"turn":turn,"seats":seats})
}
