//! `duel-grows-first-then-guards` (opt-in): a seat with one rival builds no
//! Walls early, gives one city the Colosseum in the middle game, and then
//! keeps its army close to the rival's.
//!
//! ## Why
//!
//! In a duel the one original capital decides the game. In simulated King
//! duels two wars a game began, whoever declared them, and of those that began
//! on turns 140 to 179 a rival with an army over 1.8 times ours took the
//! capital in about 70 of 100, one under 1.2 times in 6. Each part below
//! did what it should on its own and none won enough games alone: growth is
//! lost with the capital, and a saved capital is lost on score when the seat
//! has fallen behind. All three together, on 600 King maps the ideas had not
//! been tried on, won 321 games against 278 without them (z 3.9) and lost the
//! capital in 111 against 204. On 600 further maps, with the turns below read
//! off the game's own clock, it won 358 against 346 (z 1.1) and lost the capital
//! in 122 against 185 (z 5.5). The turns are Online turns, the speed it was
//! measured at; other speeds scale.
//!
//! ## What the gene does, in a two-major world
//!
//! - **Walls** ([`AdvancedAi::hold_the_early_walls`]): to turn 60 no city
//!   starts or buys Walls. The hold lasts for our own turn, on top of what
//!   the host refuses, and is taken back before the turn ends.
//! - **Colosseum** ([`AdvancedAi::claim_the_colosseum`]): from turn 85 one
//!   quiet city builds an Entertainment Complex, an Arena and the Colosseum
//!   in place of its work, unless that is a Settler or done in two turns. It
//!   is the city whose Colosseum would reach the most of our cities, among
//!   those that make all three in 25 turns. Nothing once the wonder stands.
//! - **Army** ([`AdvancedAi::match_the_rivals_army`]): from turn 110, until
//!   the rival's military strength is at most 0.9 of ours, idle cities and
//!   those with a fresh start that pays back late train soldiers, the
//!   fastest city first, as far as the Gold carries their upkeep.
//!
//! Journal: "duel-grows-first-then-guards:". Off, nothing reads it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::duel_lead_keeps_the_offensive::two_major_world;
use super::endgame_army_takes_the_queue::EndgameArmy;
use super::*;

/// The last turn without Walls. Turns here and below are Online turns.
const WALLS_HELD_TO: u32 = 60;
/// The Colosseum's first turn.
const COLOSSEUM_FROM: u32 = 85;
/// The longest the three builds may take together.
const COLOSSEUM_MAX: u32 = 25;
/// How far the Colosseum's Amenities and Culture reach.
const COLOSSEUM_REACH: i32 = 6;
/// Turns of building one more city in the Colosseum's reach is worth.
const COLOSSEUM_CITY_TURNS: f64 = 4.0;
/// The army's first turn.
const ARMY_FROM: u32 = 110;
/// The army is big enough once the rival's strength is this share of ours.
const ARMY_SHARE: f64 = 0.9;
/// The longest one soldier may take.
const SOLDIER_MAX: u32 = 12;
/// Turns over which the treasury may pay upkeep the income does not.
const UPKEEP_RESERVE_TURNS: f64 = 30.0;

type Blocks = Arc<BTreeMap<u32, BTreeSet<String>>>;

/// What the host refused before the Walls were held: builds, purchases.
pub(super) struct HeldWalls(Blocks, Blocks);

/// Online turns at this game's speed. Not `standard_duration`: that is the
/// table deals run on, which Online cuts by a third where turns are halved.
fn at_this_speed(g: &Game, online_turns: u32) -> u32 {
    online_turns * g.game_speed.cost_percent() / crate::setup::GameSpeed::Online.cost_percent()
}

impl AdvancedAi {
    fn duel_grows_first(&self, g: &Game, pid: usize) -> bool {
        self.duel_grows_first_then_guards
            && !self.base.minor
            && !self.base.barb
            && two_major_world(g, pid)
    }

    /// EXPERIMENT: by coin the same three builds at a league table of ten, from the turn
    /// their civic is known. See `deal_one_wonder_each` in `gene_screen`.
    pub(super) fn colosseum_by_coin(&self, g: &Game, pid: usize) -> bool {
        g.players[pid].counters.contains_key("exp_colosseum")
            && !self.base.minor
            && !self.base.barb
            && Self::the_space_race_decides(g, pid)
    }

    /// By that coin its civic comes right after the first government.
    pub(super) fn colosseum_wants_its_civic(&self, g: &Game, pid: usize) -> bool {
        self.colosseum_by_coin(g, pid)
            && !(g.players[pid].civics).contains(&crate::name!("games_recreation"))
    }

    /// And Builders clear Woods into it once it is started.
    pub(super) fn chops_for_the_colosseum(&self, g: &Game, pid: usize, head: &Item) -> bool {
        let Item::Wonder { wonder, .. } = head else {
            return false;
        };
        (*wonder == crate::name!("colosseum") && self.colosseum_by_coin(g, pid))
            || (*wonder == crate::name!("oxford_university")
                && g.players[pid].counters.contains_key("exp_oxford"))
    }

    /// Hold Walls out of every city's builds and purchases for this turn.
    pub(super) fn hold_the_early_walls(&self, g: &mut Game, pid: usize) -> Option<HeldWalls> {
        if !self.duel_grows_first(g, pid) || g.turn > at_this_speed(g, WALLS_HELD_TO) {
            return None;
        }
        let key = Game::production_block_key(&Item::Building {
            building: crate::name!("walls"),
        });
        let held = HeldWalls(
            Arc::clone(&g.blocked_production),
            Arc::clone(&g.blocked_purchases),
        );
        let cities = g.player_city_ids(pid);
        let with_walls = |blocks: &Blocks| {
            let mut blocks = (**blocks).clone();
            for cid in &cities {
                blocks.entry(*cid).or_default().insert(key.clone());
            }
            blocks
        };
        g.replace_blocked_production(with_walls(&held.0));
        g.replace_blocked_purchases(with_walls(&held.1));
        Some(held)
    }

    /// Give the host's own refusals back before the turn ends.
    pub(super) fn release_the_early_walls(g: &mut Game, held: Option<HeldWalls>) {
        if let Some(HeldWalls(production, purchases)) = held {
            g.replace_blocked_production((*production).clone());
            g.replace_blocked_purchases((*purchases).clone());
        }
    }

    /// The free flat tile beside `complex` where `cid`'s Colosseum would
    /// reach the most of our cities, and how many.
    fn colosseum_ground(g: &Game, cid: u32, complex: Pos, centers: &[Pos]) -> Option<(usize, Pos)> {
        let home = g.cities[&cid].pos;
        g.map
            .neighbors(complex)
            .into_iter()
            .filter(|pos| {
                *pos != home
                    && g.wdist(*pos, home) <= 3
                    && g.map.get(*pos).is_some_and(|tile| {
                        tile.owner_city == Some(cid)
                            && !tile.hills
                            && tile.resource.is_none()
                            && tile.district.is_none()
                            && tile.wonder.is_none()
                            && g.rules.is_passable(tile)
                            && !g.rules.is_water(tile)
                    })
            })
            .map(|pos| (Self::colosseum_reaches(g, pos, centers), pos))
            .max_by_key(|(reach, pos)| (*reach, std::cmp::Reverse(*pos)))
    }

    fn colosseum_reaches(g: &Game, pos: Pos, centers: &[Pos]) -> usize {
        centers
            .iter()
            .filter(|center| g.wdist(pos, **center) <= COLOSSEUM_REACH)
            .count()
    }

    /// The city and the next of its three builds, whether or not it is free.
    fn next_colosseum_build(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        let complex = crate::name!("entertainment_complex");
        let colosseum = crate::name!("colosseum");
        let arena = Item::Building {
            building: crate::name!("arena"),
        };
        let cities = g.player_city_ids(pid);
        let centers: Vec<Pos> = cities.iter().map(|cid| g.cities[cid].pos).collect();
        // A city that has begun goes on.
        let begun = cities
            .iter()
            .filter_map(|cid| {
                let city = &g.cities[cid];
                let stands = g.city_district_family_position(city, complex);
                let starts = matches!(city.queue.first(), Some(Item::District { district, .. })
                    if g.district_family(*district) == complex);
                (stands.is_some() || starts).then(|| {
                    let reach = stands
                        .and_then(|by| Self::colosseum_ground(g, *cid, by, &centers))
                        .map_or(0, |(reach, _)| reach);
                    (reach, std::cmp::Reverse(*cid))
                })
            })
            .max();
        if let Some((_, std::cmp::Reverse(cid))) = begun {
            let wonder = g
                .wonder_sites(cid, colosseum.as_str())
                .into_iter()
                .max_by_key(|pos| {
                    (
                        Self::colosseum_reaches(g, *pos, &centers),
                        std::cmp::Reverse(*pos),
                    )
                })
                .map(|pos| Item::Wonder {
                    wonder: colosseum,
                    pos,
                });
            return wonder
                .into_iter()
                .chain([arena])
                .find(|item| g.can_produce(pid, cid, item))
                .map(|item| (cid, item));
        }
        let most = f64::from(at_this_speed(g, COLOSSEUM_MAX));
        cities
            .iter()
            .filter(|cid| self.duel_city_is_quiet(g, **cid))
            .flat_map(|cid| {
                g.producible_items(pid, *cid)
                    .into_iter()
                    .map(move |item| (*cid, item))
            })
            .filter_map(|(cid, item)| {
                let Item::District { district, pos } = &item else {
                    return None;
                };
                if g.district_family(*district) != complex {
                    return None;
                }
                let (reach, ground) = Self::colosseum_ground(g, cid, *pos, &centers)?;
                let wonder = Item::Wonder {
                    wonder: colosseum,
                    pos: ground,
                };
                let cost: f64 = [&item, &arena, &wonder]
                    .into_iter()
                    .map(|item| g.item_cost_for_city(pid, cid, item))
                    .sum();
                let turns = cost / g.city_yields(cid).production.max(0.1);
                (turns <= most).then_some((reach as f64 * COLOSSEUM_CITY_TURNS - turns, cid, item))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
            .map(|(_, cid, item)| (cid, item))
    }

    /// EXPERIMENT: by coin, the city that weighs best on how many of our cities the
    /// Wonder would reach and how soon it stands, a Settler at the head of its queue
    /// waited for. A city with the Complex or the Arena has less left to build.
    fn next_colosseum_build_by_coin(&self, g: &Game, pid: usize) -> Option<(u32, Item)> {
        let complex = crate::name!("entertainment_complex");
        let colosseum = crate::name!("colosseum");
        let arena = Item::Building {
            building: crate::name!("arena"),
        };
        let cities = g.player_city_ids(pid);
        let centers: Vec<Pos> = cities.iter().map(|cid| g.cities[cid].pos).collect();
        let mut best: Option<(f64, u32, Item)> = None;
        for cid in cities {
            let city = &g.cities[&cid];
            let head = city.queue.first();
            if matches!(head, Some(Item::Wonder { wonder, .. }) if *wonder == colosseum) {
                return None;
            }
            if !self.duel_city_is_quiet(g, cid) {
                continue;
            }
            let made = g.city_yields(cid).production.max(0.5);
            let turns_for = |item: &Item| g.item_remaining_cost_for_city(pid, cid, item) / made;
            let is_complex = |item: &Item| match item {
                Item::District { district, pos } if g.district_family(*district) == complex => {
                    Some(*pos)
                }
                _ => None,
            };
            let wait = head.map_or(0.0, |head| {
                let turns = turns_for(head);
                let first = matches!(head, Item::Unit { unit } if *unit == "settler");
                if (first || turns <= 2.0) && is_complex(head).is_none() {
                    turns
                } else {
                    0.0
                }
            });
            // The Complex that stands or is being built, or each place for a new one.
            let mut plans: Vec<(Pos, Option<Item>)> = Vec::new();
            if let Some(pos) = g.city_district_family_position(city, complex) {
                plans.push((pos, None));
            } else if let Some((pos, item)) = head.and_then(|head| Some((is_complex(head)?, head)))
            {
                plans.push((pos, Some(item.clone())));
            } else {
                for item in g.producible_items(pid, cid) {
                    if let Some(pos) = is_complex(&item) {
                        plans.push((pos, Some(item)));
                    }
                }
            }
            let has_arena = city.buildings.contains(&crate::name!("arena"));
            for (by, start) in plans {
                let sites = g.wonder_sites(cid, colosseum.as_str());
                let listed = sites
                    .into_iter()
                    .map(|pos| (Self::colosseum_reaches(g, pos, &centers), pos))
                    .max_by_key(|(reach, pos)| (*reach, std::cmp::Reverse(*pos)));
                let ground = listed.or_else(|| Self::colosseum_ground(g, cid, by, &centers));
                let Some((reach, pos)) = ground else {
                    continue;
                };
                let wonder = Item::Wonder {
                    wonder: colosseum,
                    pos,
                };
                let mut turns = wait + turns_for(&wonder);
                if !has_arena {
                    turns += turns_for(&arena);
                }
                let new = start.is_some();
                turns += start.as_ref().map_or(0.0, turns_for);
                let next = match start {
                    Some(item) => item,
                    None if has_arena => wonder,
                    None => arena.clone(),
                };
                let longest = COLOSSEUM_MAX + if new { 5 } else { 15 };
                if turns > f64::from(at_this_speed(g, longest))
                    || (!new && head != Some(&next) && !g.can_produce(pid, cid, &next))
                {
                    continue;
                }
                let score = reach as f64 * COLOSSEUM_CITY_TURNS - turns;
                if best.as_ref().is_none_or(|(most, ..)| score > *most) {
                    best = Some((score, cid, next));
                }
            }
        }
        best.map(|(_, cid, item)| (cid, item))
    }

    fn duel_city_is_quiet(&self, g: &Game, cid: u32) -> bool {
        let hit = g.cities[&cid].last_attacked;
        self.plan.as_ref().and_then(|plan| plan.threatened_city) != Some(cid)
            && !(hit > 0 && g.turn.saturating_sub(hit) <= 4)
    }

    /// See the module: the Entertainment Complex, the Arena, the Colosseum.
    pub(super) fn claim_the_colosseum(&self, g: &mut Game, pid: usize) {
        let by_coin = self.colosseum_by_coin(g, pid);
        let in_a_duel = self.duel_grows_first(g, pid) && g.turn >= at_this_speed(g, COLOSSEUM_FROM);
        // A seat is told of a Wonder finished in a city it has never seen.
        let gone = by_coin && (g.host_unavailable_wonders).contains(&crate::name!("colosseum"));
        if !(in_a_duel || by_coin)
            || gone
            || g.map
                .tiles
                .values()
                .any(|tile| tile.wonder == Some(crate::name!("colosseum")))
        {
            return;
        }
        let next = if by_coin {
            self.next_colosseum_build_by_coin(g, pid)
        } else {
            self.next_colosseum_build(g, pid)
        };
        let Some((city, item)) = next else {
            return;
        };
        let head = g.cities[&city].queue.first();
        let finishes_first = head.is_some_and(|head| {
            let left = g.item_cost_for_city(pid, city, head) - g.cities[&city].production;
            *head == item
                || matches!(head, Item::Unit { unit } if *unit == "settler")
                || left / g.city_yields(city).production.max(0.1) <= 2.0
        });
        if finishes_first || !self.duel_city_is_quiet(g, city) {
            return;
        }
        let displaced = head.map_or_else(|| "nothing".to_string(), Self::plain_item);
        let name = Self::plain_item(&item);
        if g.apply(pid, &Action::Produce { city, item }).is_ok() {
            think!(self.journal(), Economy, Decision,
                   "{} starts {name} on the way to the Colosseum", g.cities[&city].name;
                   "duel-grows-first-then-guards: it goes ahead of {displaced}");
        }
    }

    /// See the module: soldiers while our army trails the rival's.
    pub(super) fn match_the_rivals_army(&self, g: &mut Game, pid: usize, plan: &StrategicPlan) {
        if !self.duel_grows_first(g, pid) || g.turn < at_this_speed(g, ARMY_FROM) {
            return;
        }
        let theirs = g
            .players
            .iter()
            .filter(|other| other.id != pid && other.alive && other.is_major())
            .map(|other| g.military_power(other.id))
            .fold(0.0, f64::max);
        let mut cities = g.player_city_ids(pid);
        let strength = |g: &Game, unit: Name| Game::unit_military_strength(&g.rules.units[unit]);
        let mut ours = g.military_power(pid);
        for cid in &cities {
            if let Some(Item::Unit { unit }) = g.cities[cid].queue.first() {
                if g.rules.units[*unit].class == "military" {
                    ours += strength(g, *unit);
                }
            }
        }
        let mut army = EndgameArmy::of(g, pid, &cities);
        let mut room =
            g.players[pid].gold_per_turn + g.players[pid].gold.max(0.0) / UPKEEP_RESERVE_TURNS;
        let longest = f64::from(at_this_speed(g, SOLDIER_MAX));
        cities.sort_by_shared(|a, b| {
            g.city_yields(*b)
                .production
                .total_cmp(&g.city_yields(*a).production)
                .then(a.cmp(b))
        });
        for city in cities {
            if ours * ARMY_SHARE >= theirs {
                return;
            }
            let head = g.cities[&city].queue.first().cloned();
            if head.as_ref().is_some_and(|item| {
                !self.endgame_long_payback(g, item)
                    || g.item_invested_production(city, item)
                        >= 0.5 * g.item_cost_for_city(pid, city, item).max(1.0)
            }) || Self::endgame_city_keeps_its_queue(g, pid, city, plan)
            {
                continue;
            }
            let Some(unit) = self.duel_soldier(g, pid, city, &army) else {
                continue;
            };
            let item = Item::Unit { unit };
            let upkeep = Self::item_added_upkeep(g, &item)
                - head
                    .as_ref()
                    .map_or(0.0, |item| Self::item_added_upkeep(g, item));
            if room < upkeep {
                return;
            }
            if self.production_build_turns(g, pid, city, &item) > longest
                || g.apply(pid, &Action::Produce { city, item }).is_err()
            {
                continue;
            }
            room -= upkeep;
            army.count(g, unit);
            ours += strength(g, unit);
            think!(self.journal(), Military, Decision,
                   "{} trains {unit} to keep up with the rival's army", g.cities[&city].name;
                   "duel-grows-first-then-guards: our strength with it {ours:.0}, theirs \
                    {theirs:.0}; it goes ahead of {}",
                   head.as_ref().map_or_else(|| "nothing".to_string(), Self::plain_item));
        }
    }

    /// The soldier the army lacks. A siege gun defends nothing: a front-line
    /// soldier in its place.
    fn duel_soldier(&self, g: &Game, pid: usize, city: u32, army: &EndgameArmy) -> Option<Name> {
        let siege = |unit: &str| g.rules.units[&Name::new(unit)].promotion_class == "siege";
        self.base
            .combined_arms_unit(g, pid, city, army.melee, army.ranged)
            .and_then(|unit| {
                if siege(&unit) {
                    self.base.best_military(g, pid, city, Some(false))
                } else {
                    Some(unit)
                }
            })
            .filter(|unit| !siege(unit))
            .map(|unit| Name::new(&unit))
    }
}

#[cfg(test)]
mod tests;
