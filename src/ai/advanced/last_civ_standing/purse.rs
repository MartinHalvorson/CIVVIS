//! The survivor's purse. With every rival civilization gone nobody can use a
//! seat's weakness against it, and nothing but Gold stands between it and the
//! last city-states: one of 39 cities earned 518 Gold a turn, owed 772, lost
//! every soldier the turn it was built, and stood before seven city-states for
//! 430 turns (seed 7531).
//!
//! While a rival lives the same project costs more than it brings: tried on
//! every seat of a six-handed war, it made them weaker.

use super::*;

/// Gold a turn above its debts the survivor raises, for the army that takes
/// the rest.
#[allow(non_snake_case)]
#[inline(always)]
fn SURVIVORS_ARMY() -> f64 { crate::ai::knobs::f(1718, 60.0) }

impl AdvancedAi {
    /// Whether a rival civilization still fights `pid`.
    pub(super) fn final_war_has_a_rival(g: &Game, pid: usize) -> bool {
        g.players
            .iter()
            .any(|player| player.alive && player.is_major() && g.fight_to_the_last(pid, player.id))
    }

    /// The project that turns this city's Production into Gold, and the Gold a
    /// turn it pays.
    fn gold_project<'a>(
        g: &Game,
        cid: u32,
        offered: impl IntoIterator<Item = &'a Item>,
    ) -> Option<(Item, f64)> {
        let production = g.city_yields(cid).production;
        offered
            .into_iter()
            .filter_map(|item| {
                let Item::Project { project } = item else {
                    return None;
                };
                let gold = g.rules.projects[*project].ongoing_yields.get("gold")?;
                Some((item.clone(), production * gold / 100.0))
            })
            .max_by(|left, right| left.1.total_cmp(&right.1))
    }

    /// What a city does about a debt no project covers: mends the district its trade
    /// runs through, then a building that earns, then builds what is missing.
    /// Set straight to the project, 11 Banks and 12 Markets of that empire
    /// stayed in ruins for 400 turns, each still charging its upkeep; and with
    /// the project alone it never got out of debt, because the Amenities a
    /// deficit takes cost it two fifths of all it earned.
    fn gold_works(g: &Game, offered: &[Item]) -> Option<Item> {
        let family = |district: Name| {
            let replaced = g.rules.districts[district].replaces.as_deref();
            replaced.map_or(district, Name::new)
        };
        let earns = |building: &Name| {
            let building = g.rules.buildings.get(*building);
            building.is_some_and(|spec| spec.yields.gold > spec.maintenance)
        };
        let hub = crate::name!("commercial_hub");
        let rank = |item: &Item| match item {
            Item::Repair { repair, pos } if repair == "district" => {
                let district = g.map.get(*pos).and_then(|tile| tile.district);
                district
                    .is_some_and(|district| {
                        family(district) == hub || family(district) == crate::name!("harbor")
                    })
                    .then_some(0)
            }
            Item::Repair { repair, .. } => earns(repair).then_some(1),
            Item::Building { building } => earns(building).then_some(2),
            Item::District { district, .. } => (family(*district) == hub).then_some(3),
            _ => None,
        };
        offered
            .iter()
            .filter_map(|item| Some((rank(item)?, item)))
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, item)| item.clone())
    }

    /// Gold a turn a bankrupt survivor has to raise: its deficit without the
    /// projects already running, and an army's pay.
    fn survivors_debt(g: &Game, pid: usize) -> f64 {
        if !fights_the_final_war(g, pid) || Self::final_war_has_a_rival(g, pid) {
            return 0.0;
        }
        let raised: f64 = g
            .player_city_ids(pid)
            .into_iter()
            .filter_map(|cid| Self::gold_project(g, cid, g.cities[&cid].queue.first()))
            .map(|(_, gold)| gold)
            .sum();
        let player = &g.players[pid];
        let bare = player.gold_per_turn - raised;
        if bare >= 0.0 || player.gold >= FINAL_WAR_DEFICIT_RUNWAY() * -bare {
            return 0.0;
        }
        SURVIVORS_ARMY() - bare
    }

    /// The cities that earn the survivor its keep: the richest at their Gold
    /// projects until the debt is covered, and where all of them together do
    /// not cover it, whatever can still be mended or built that earns. They
    /// are left alone for the rest of the turn.
    pub(super) fn final_war_pays_its_way(&self, g: &mut Game, pid: usize) -> BTreeSet<u32> {
        let mut paying = BTreeSet::new();
        let mut debt = Self::survivors_debt(g, pid);
        if debt <= 0.0 {
            return paying;
        }
        // By city: its project and what that pays, and its works.
        type Offer = (u32, Option<(Item, f64)>, Option<Item>);
        let offers: Vec<Offer> = g
            .player_city_ids(pid)
            .into_iter()
            .map(|cid| {
                let offered = g.producible_items(pid, cid);
                let project = Self::gold_project(g, cid, &offered).filter(|(_, gold)| *gold > 0.0);
                (cid, project, Self::gold_works(g, &offered))
            })
            .collect();
        let most: f64 = offers
            .iter()
            .filter_map(|(_, project, _)| project.as_ref())
            .map(|(_, gold)| gold)
            .sum();
        let mut orders: Vec<(u32, Item, f64)> = offers
            .into_iter()
            .filter_map(|(cid, project, works)| match works {
                // Works pay later: for a debt no projects cover today.
                Some(works) if most < debt => Some((cid, works, 0.0)),
                _ => project.map(|(item, gold)| (cid, item, gold)),
            })
            .collect();
        orders.sort_by_shared(|left, right| {
            let works = |order: &(u32, Item, f64)| order.2 <= 0.0;
            works(right)
                .cmp(&works(left))
                .then_with(|| right.2.total_cmp(&left.2))
                .then_with(|| left.0.cmp(&right.0))
        });
        let mut turned = 0;
        for (cid, item, gold) in orders {
            if debt <= 0.0 {
                break;
            }
            if g.cities[&cid].queue.first() != Some(&item) {
                if g.apply(pid, &Action::Produce { city: cid, item }).is_err() {
                    continue;
                }
                turned += 1;
            }
            paying.insert(cid);
            debt -= gold;
        }
        if turned > 0 {
            think!(self.journal(), Cities, Decision,
                "{turned} cities turn to Gold to pay for the last of the war";
                "an empty treasury disbands every soldier it trains, and no rival is left to press us meanwhile; {} cities pay in all", paying.len());
        }
        paying
    }
}
