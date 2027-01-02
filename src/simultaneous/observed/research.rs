//! A major may read the rules directly, before AdvancedAi has made its
//! own planning view. Give it the same research and civic menus the host
//! exports and an independent guess behind each, even on the first look.
use super::Game;
use crate::name::Name;
use crate::rules::Rules;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

struct Guess {
    source: u64,
    rules: Arc<Rules>,
}

thread_local! {
    // Keep at most one ruleset per seat. Never cache a player's progress
    // or the real layout. Rules::id changes on every edit and on reload.
    static GUESSES: RefCell<Vec<Option<Guess>>> = const { RefCell::new(Vec::new()) };
}

fn guess(view: &Game, seat: usize, source: u64) -> Arc<Rules> {
    GUESSES.with(|guesses| {
        let mut entries = guesses.borrow_mut();
        if entries.len() <= seat {
            entries.resize_with(seat + 1, || None);
        }
        if let Some(old) = &entries[seat] {
            if old.source == source {
                return Arc::clone(&old.rules);
            }
        }
        // Match the first-turn seed of hidden_future_tree::guess_seed.
        // Only the seat number varies, so loading a later turn, playing
        // the other arm first or changing worker threads cannot reroll it.
        let seed =
            0x9e37_79b9 ^ seat as u64 ^ (seat as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let prior = Rules::for_game(seed, None, view.base_ruleset, view.future_era);
        // The live export quotes only what the trees show. A hidden node's
        // cost would give away whether it sits in the first or second
        // randomized column.
        let mut rules = Arc::clone(&view.rules);
        let sheet = Rules::edit(&mut rules);
        for (name, spec) in sheet.techs.iter_mut() {
            if spec.random_prereqs {
                spec.requires.clone_from(&prior.techs[name].requires);
                spec.cost = prior.techs[name].cost;
            }
        }
        for (name, spec) in sheet.civics.iter_mut() {
            if spec.random_prereqs {
                spec.requires.clone_from(&prior.civics[name].requires);
                spec.cost = prior.civics[name].cost;
            }
        }
        sheet.index_tech_ancestors();
        sheet.index_civic_ancestors();
        entries[seat] = Some(Guess {
            source,
            rules: Arc::clone(&rules),
        });
        rules
    })
}

// As for Game::shown_research_tree, export a revealed node only when
// all its parents are shown too (CivvisMenus.civic_tree).
fn shown_civics(view: &Game, seat: usize) -> (BTreeMap<Name, Vec<Name>>, BTreeMap<Name, bool>) {
    let player = &view.players[seat];
    let shown = |name: &Name| {
        let spec = &view.rules.civics[name];
        !spec.random_prereqs
            || player.civics.contains(name)
            || player.boosted_civics.contains(name)
            || spec
                .requires
                .iter()
                .any(|parent| player.civics.contains(parent))
    };
    let mut nodes = BTreeMap::new();
    let mut offered = BTreeMap::new();
    for (name, spec) in view.rules.civics.iter() {
        if shown(name) && spec.requires.iter().all(&shown) {
            nodes.insert(*name, spec.requires.clone());
            let can = (!player.civics.contains(name) || spec.repeatable)
                && spec
                    .requires
                    .iter()
                    .all(|parent| player.civics.contains(parent));
            offered.insert(*name, can);
        }
    }
    (nodes, offered)
}

pub(super) fn show(view: &mut Game, seat: usize, source: u64) {
    // A mirrored observation already has its own draw and eligibility.
    if !view.host_revealed_research.is_empty()
        || !view.host_revealed_civics.is_empty()
        || !view.host_research_eligibility.is_empty()
        || !view.host_civic_eligibility.is_empty()
        || !(view.rules.techs.values().any(|spec| spec.random_prereqs)
            || view.rules.civics.values().any(|spec| spec.random_prereqs))
    {
        return;
    }
    let (techs, research) = view.shown_research_tree(seat);
    let tech_costs = view.shown_future_prices(seat);
    let (civics, progress) = shown_civics(view, seat);
    let civic_costs: Vec<_> = civics
        .keys()
        .filter(|name| view.rules.civics[name].random_prereqs)
        .map(|name| (*name, view.rules.civics[name].cost))
        .collect();
    view.rules = guess(view, seat, source);
    // Every observed parent is also shown. An invalid overlay is an
    // engine error, never permission to give the controller the real draw.
    view.set_host_research_prerequisites(techs)
        .expect("valid observed technology tree");
    view.price_the_shown_future(&tech_costs);
    view.set_host_civic_prerequisites(civics)
        .expect("valid observed civic tree");
    if !civic_costs.is_empty() {
        let sheet = Rules::edit(&mut view.rules);
        for (name, cost) in civic_costs {
            sheet.civics.get_mut(name).unwrap().cost = cost;
        }
    }
    view.host_research_eligibility = Arc::new(BTreeMap::from([(seat, research)]));
    view.host_civic_eligibility = Arc::new(BTreeMap::from([(seat, progress)]));
}
