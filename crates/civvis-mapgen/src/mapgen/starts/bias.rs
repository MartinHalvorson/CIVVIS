//! Which civilization is given which start: `__InitStartBias` and what it
//! calls in `AssignStartingPlots.lua`.
//!
//! Every seat opens with the whole list of starts. Tier by tier, the seats
//! with a `StartBias*` row in that tier take a turn in a shuffled order, and
//! each keeps only the starts that answer its row, if any does. A seat left
//! with one start owns it, and it comes off every other list. At the end of a
//! tier each of its seats reserves the first start still on its list. When the
//! last tier is done the first start on each list is the seat's own.
//!
//! So Tier 1 chooses before Tier 2 has a say, and a start that answers nothing
//! costs a seat nothing: its list is only ever narrowed by a match.
//!
//! City-states are dealt the same way after the majors, over shorter ranges.

use super::*;
use crate::rules::{StartBias, StartPlacement};

mod premier;

/// What one kind of row asks a start for, in the order the script asks.
enum Wanted<'a> {
    Resource(&'a [String]),
    Feature(&'a [Name]),
    AvoidFeature(&'a [Name]),
    Placement(StartPlacement),
    Terrain(Vec<(Name, Option<bool>)>),
    River,
}

struct Rows<'a> {
    wanted: Wanted<'a>,
    /// How many shipped rows this stands for. A seat is put in its tier's
    /// shuffle once for each.
    count: usize,
}

/// Deal the majors' starts. A civilization that is not Civilization VI's own
/// has no rows, and takes what is left like any other without one.
pub fn assign_starts_by_bias(
    rules: &Rules,
    wm: &WorldMap,
    sites: &mut [Pos],
    civs: &[String],
    rng: &mut Rng,
) {
    // The starts at sea are theirs alone, and come after the others.
    let afloat = |site: &Pos| wm.get(*site).is_some_and(|tile| rules.is_water(tile));
    let ashore = sites.iter().take_while(|site| !afloat(site)).count();
    let mut at_sea = sites[ashore..].to_vec();
    let mut on_land: Vec<usize> = Vec::with_capacity(ashore);
    let mut dealt: Vec<(usize, Pos)> = Vec::with_capacity(sites.len());
    for (seat, civ) in civs.iter().enumerate().take(sites.len()) {
        if !at_sea.is_empty() && starts_at_sea(rules, civ) {
            dealt.push((seat, at_sea.remove(0)));
        } else {
            on_land.push(seat);
        }
    }
    let biases: Vec<Option<&StartBias>> = on_land
        .iter()
        .map(|seat| major_bias(rules, &civs[*seat]))
        .collect();
    deal(wm, &mut sites[..ashore], &biases, false, rng);
    dealt.extend(on_land.into_iter().zip(sites.iter().copied()));
    for (seat, site) in dealt {
        sites[seat] = site;
    }
}

/// Whether a civilization opens at sea where the map has room for it.
pub fn starts_at_sea(rules: &Rules, civ: &str) -> bool {
    leader_roster::uses_civ6_mechanics(civ)
        && rules.civs.get(civ).is_some_and(|civ| civ.starts_at_sea)
}

/// Deal the city-states' starts among them.
pub fn assign_city_states_by_bias(
    rules: &Rules,
    wm: &WorldMap,
    sites: &mut [Pos],
    names: &[String],
    rng: &mut Rng,
) {
    let biases: Vec<Option<&StartBias>> = names
        .iter()
        .map(|name| {
            let roster = &rules.city_states.roster;
            let seat = roster.iter().find(|seat| seat.name == *name)?;
            seat.start_bias.as_ref()
        })
        .take(sites.len())
        .collect();
    deal(wm, sites, &biases, true, rng);
}

fn major_bias<'a>(rules: &'a Rules, civ: &str) -> Option<&'a StartBias> {
    if !leader_roster::uses_civ6_mechanics(civ)
        && !civvis_rules::premier::expanded::has_identity(rules, civ)
    {
        return None;
    }
    rules.civs.get(civ)?.start_bias.as_ref()
}

/// Whether a start answers any of a civilization's rows.
pub fn start_answers_bias(rules: &Rules, wm: &WorldMap, start: Pos, civ: &str) -> bool {
    major_bias(rules, civ).is_some_and(|bias| {
        (1..=last_tier(bias)).any(|tier| {
            let rows = rows_of(bias, tier);
            rows.iter()
                .any(|rows| !answers(wm, &[start], &rows.wanted, false).is_empty())
        })
    })
}

fn last_tier(bias: &StartBias) -> i32 {
    let terrain = bias.terrain.iter().map(|row| row.tier).max().unwrap_or(0);
    terrain
        .max(bias.feature_tier)
        .max(bias.resource_tier)
        .max(bias.river_tier)
        .max(i32::from(bias.placement.is_some()))
        .max(
            bias.additional
                .iter()
                .map(|row| row.tier)
                .max()
                .unwrap_or(0),
        )
}

fn rows_of(bias: &StartBias, tier: i32) -> Vec<Rows<'_>> {
    let mut rows = Vec::new();
    if bias.resource_tier == tier && !bias.resource.is_empty() {
        rows.push(Rows {
            wanted: Wanted::Resource(&bias.resource),
            count: bias.resource.len(),
        });
    }
    if bias.feature_tier == tier && !bias.feature.is_empty() {
        rows.push(Rows {
            wanted: Wanted::Feature(&bias.feature),
            count: bias.feature.len(),
        });
    }
    for row in bias.additional.iter().filter(|row| row.tier == tier) {
        if !row.resource.is_empty() {
            rows.push(Rows {
                wanted: Wanted::Resource(&row.resource),
                count: row.resource.len(),
            });
        }
        if !row.feature.is_empty() {
            rows.push(Rows {
                wanted: Wanted::Feature(&row.feature),
                count: row.feature.len(),
            });
        }
        if !row.avoid_feature.is_empty() {
            rows.push(Rows {
                wanted: Wanted::AvoidFeature(&row.avoid_feature),
                count: row.avoid_feature.len(),
            });
        }
    }
    if tier == 1 {
        if let Some(condition) = bias.placement {
            rows.push(Rows {
                wanted: Wanted::Placement(condition),
                count: 1,
            });
        }
    }
    let terrain: Vec<(Name, Option<bool>)> = bias
        .terrain
        .iter()
        .filter(|row| row.tier == tier)
        .map(|row| (row.terrain, row.hills))
        .collect();
    if !terrain.is_empty() {
        // Flat ground and its Hills are two terrains to the game. A Coast and
        // a Mountain have no Hills.
        let two = |terrain: Name| !matches!(terrain.as_str(), "coast" | "ocean" | "mountain");
        rows.push(Rows {
            count: terrain
                .iter()
                .map(|(terrain, hills)| 1 + usize::from(hills.is_none() && two(*terrain)))
                .sum(),
            wanted: Wanted::Terrain(terrain),
        });
    }
    if bias.river_tier == tier {
        rows.push(Rows {
            wanted: Wanted::River,
            count: 1,
        });
    }
    rows
}

fn deal(
    wm: &WorldMap,
    sites: &mut [Pos],
    biases: &[Option<&StartBias>],
    minor: bool,
    rng: &mut Rng,
) {
    let seats = sites.len().min(biases.len());
    if seats < 2 || wm.portal_zones().is_some() {
        return;
    }
    let starts: Vec<Pos> = sites[..seats].to_vec();
    let mut lists = Lists(vec![starts.clone(); seats]);
    // The script reads the last tier off the whole of its four tables, not off
    // the seats in the game.
    const LAST_TIER: i32 = 5;
    for tier in 1..=LAST_TIER {
        let mut turns: Vec<usize> = Vec::new();
        for (seat, bias) in biases.iter().enumerate() {
            let Some(bias) = bias else { continue };
            let count = rows_of(bias, tier).iter().map(|rows| rows.count).sum();
            turns.extend(std::iter::repeat_n(seat, count));
        }
        let turns = resources::shuffled(rng, &turns);
        for seat in &turns {
            for rows in rows_of(biases[*seat].unwrap(), tier) {
                lists.narrow(*seat, answers(wm, &lists.0[*seat], &rows.wanted, minor));
            }
        }
        if tier < LAST_TIER {
            for seat in &turns {
                if lists.0[*seat].len() > 1 {
                    lists.claim(lists.0[*seat][0], *seat);
                }
            }
        } else {
            for seat in 0..seats {
                if lists.0[seat].len() > 1 {
                    for start in lists.0[seat].clone() {
                        if lists.0[seat].contains(&start) {
                            lists.claim(start, seat);
                        }
                    }
                }
            }
        }
    }
    // "Safety net for starting plots": a seat left with nothing takes the
    // first start nobody's list accounts for.
    let mut taken: BTreeSet<Pos> = BTreeSet::new();
    let mut dealt: Vec<Option<Pos>> = Vec::with_capacity(seats);
    for list in &lists.0 {
        let own = list.iter().copied().find(|start| !taken.contains(start));
        taken.extend(own);
        dealt.push(own);
    }
    let mut spare = starts.iter().filter(|start| !taken.contains(start));
    for (site, own) in sites.iter_mut().zip(dealt) {
        *site = own.unwrap_or_else(|| *spare.next().expect("as many starts as seats"));
    }
}

/// The starts still open to each seat (`playerStarts`).
struct Lists(Vec<Vec<Pos>>);

impl Lists {
    /// What each `__StartBias*` does with the starts that answered.
    fn narrow(&mut self, seat: usize, answered: Vec<Pos>) {
        match answered.as_slice() {
            [] => {}
            [only] => {
                let only = *only;
                self.0[seat] = answered;
                self.claim(only, seat);
            }
            _ => self.0[seat] = answered,
        }
    }

    /// `__StartBiasPlotRemoval`: the start comes off every other list, and a
    /// list that leaves with one start claims that one in turn.
    fn claim(&mut self, start: Pos, seat: usize) {
        for other in 0..self.0.len() {
            if other == seat {
                continue;
            }
            let Some(at) = self.0[other].iter().position(|open| *open == start) else {
                continue;
            };
            self.0[other].remove(at);
            if let [last] = self.0[other][..] {
                self.claim(last, other);
            }
        }
    }
}

/// The starts on a list that answer a row. Features and terrain put the start
/// with the most of it first; the others keep their order.
fn answers(wm: &WorldMap, list: &[Pos], wanted: &Wanted<'_>, minor: bool) -> Vec<Pos> {
    let near = |start: Pos, range: i32, high: i32| sites::script_walk(wm, start, -range, high);
    let holds = |plot: Pos, test: &dyn Fn(&Tile) -> bool| wm.get(plot).is_some_and(test);
    match wanted {
        Wanted::Resource(resources) => {
            let range = if minor { 1 } else { 2 };
            let grows = |tile: &Tile| {
                tile.resource
                    .is_some_and(|grown| resources.iter().any(|row| grown == row.as_str()))
            };
            list.iter()
                .copied()
                .filter(|start| {
                    let mut plots = near(*start, range, range).into_iter();
                    plots.any(|plot| holds(plot, &grows))
                })
                .collect()
        }
        Wanted::Feature(features) => {
            let range = if minor { 2 } else { 3 };
            let stands = |tile: &Tile| tile.feature.is_some_and(|f| features.contains(&f));
            most_first(list, |start| {
                let plots = near(start, range, range - 1);
                let beside = plots
                    .iter()
                    .filter(|plot| **plot != start && holds(**plot, &stands))
                    .count();
                // The start's own plot answers the row and is not counted.
                (beside > 0 || holds(start, &stands)).then_some(beside)
            })
        }
        Wanted::Terrain(terrain) => {
            let range = if minor { 2 } else { 3 };
            let lies = |tile: &Tile| {
                terrain.iter().any(|(terrain, hills)| {
                    tile.terrain == *terrain && hills.is_none_or(|hills| hills == tile.hills)
                })
            };
            most_first(list, |start| {
                let plots = near(start, range, range - 1);
                let beside = plots
                    .iter()
                    .filter(|plot| **plot != start && holds(**plot, &lies))
                    .count();
                // Here it is counted and does not answer the row.
                (beside > 0).then(|| beside + usize::from(holds(start, &lies)))
            })
        }
        Wanted::Placement(condition) => premier::choose(wm, list, *condition),
        Wanted::AvoidFeature(features) => list
            .iter()
            .copied()
            .filter(|site| {
                !wm.disk_any(*site, 3, |at| {
                    wm.tiles[&at]
                        .feature
                        .is_some_and(|kind| features.contains(&kind))
                })
            })
            .collect(),
        Wanted::River => {
            let on_river = |range: i32| -> Vec<Pos> {
                let flows = |tile: &Tile| tile.has_river();
                list.iter()
                    .copied()
                    .filter(|start| {
                        let mut plots = near(*start, range, range - 1).into_iter();
                        plots.any(|plot| holds(plot, &flows))
                    })
                    .collect()
            };
            let close = on_river(1);
            if close.is_empty() && !minor {
                on_river(3)
            } else {
                close
            }
        }
    }
}

/// `__SortByArray`: the highest value first, and the earlier of two equals.
fn most_first(list: &[Pos], value: impl Fn(Pos) -> Option<usize>) -> Vec<Pos> {
    let mut valued: Vec<(usize, Pos)> = list
        .iter()
        .filter_map(|start| Some((value(*start)?, *start)))
        .collect();
    valued.sort_by_key_shared(|(value, _)| std::cmp::Reverse(*value));
    valued.into_iter().map(|(_, start)| start).collect()
}
