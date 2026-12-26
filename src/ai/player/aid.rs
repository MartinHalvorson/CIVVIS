//! A single finish-line Aid Request policy; adapters supply observed facts.
use crate::game::{Action, DealItems, Game, Item};

pub const FINISH_WINDOW: i64 = 3;
/// Gold a gift leaves behind. It was 100, and live seats watched Aid Requests
/// nobody had scored on close while holding 24 to 98 Gold, one short gift from
/// 2 Diplomatic Victory points and 100 Favor.
const GOLD_RESERVE: f64 = 10.0;
/// The most Gold one gift may carry: a Send Aid project's score, or twice that
/// from [`LAST_TURNS`] on, when a rival has the least time left to answer.
/// First place pays 100 Favor beside its points, and rivals have paid us 5 to
/// 24 Gold for each point of Favor.
const GIFT_MAX: f64 = 200.0;
const LAST_GIFT_MAX: f64 = 400.0;
const LAST_TURNS: i64 = 1;
/// The least Gold an Unfriendly or Denounced rival is offered. Live, 12-20 to
/// 12-22: such a rival took a 1-Gold gift once in 16 and a gift of 30 to 100
/// Gold 64 times in 101, 30 as often as 100. A refused gift scores nothing.
const COLD_GIFT: f64 = 30.0;

pub struct Opportunity<'a> {
    pub kind: &'a str,
    pub target: i64,
    pub turns_left: i64,
    pub begun: bool,
    pub member: bool,
    pub ours: Option<f64>,
    pub leader: Option<f64>,
    pub peaceful_met_target: bool,
    /// The recipient is Unfriendly to us or has denounced us.
    pub cold: bool,
    pub project_finishes: bool,
}

pub fn is_aid(kind: &str) -> bool {
    matches!(
        kind.trim(),
        "EMERGENCY_SEND_AID" | "EMERGENCY_SEND_MILITARY_AID"
    )
}

/// Keep [`GOLD_RESERVE`], spend at most [`GIFT_MAX`] ([`LAST_GIFT_MAX`] at the
/// very end), and choose the earliest deadline, cheapest gift, then recipient
/// deterministically. A cold recipient is offered at least [`COLD_GIFT`].
/// A score below zero is still falling (Firaxis charges a bad CO2 footprint
/// every turn), so the gift covers that debt twice: once to reach zero, once
/// for the turns that are left.
/// Missing/non-finite scoreboard facts are not a zero-score rival.
pub fn choose<'a, 'b>(
    gold: f64,
    opportunities: &'a [Opportunity<'b>],
) -> Option<(&'a Opportunity<'b>, i64)> {
    if !gold.is_finite() {
        return None;
    }
    opportunities
        .iter()
        .filter_map(|op| {
            if !is_aid(op.kind)
                || !op.begun
                || !op.member
                || op.target < 0
                || !(0..=FINISH_WINDOW).contains(&op.turns_left)
                || !op.peaceful_met_target
                || op.project_finishes
            {
                return None;
            }
            let ours = op.ours.filter(|v| v.is_finite())?;
            let leader = op.leader.filter(|v| v.is_finite() && *v >= 0.0)?;
            if ours > leader {
                return None;
            }
            let gap = (leader - ours).floor() + 1.0 + (-ours).max(0.0).ceil();
            let amount = if op.cold { gap.max(COLD_GIFT) } else { gap };
            let most = if op.turns_left <= LAST_TURNS {
                LAST_GIFT_MAX
            } else {
                GIFT_MAX
            };
            (amount <= most && amount <= gold - GOLD_RESERVE).then_some((op, amount as i64))
        })
        .min_by_key(|(op, amount)| (op.turns_left, *amount, op.target))
}

/// Native facts use the same public tracker and own-city production estimate
/// represented by the live export. No opponent production or treasury is read.
pub(super) fn plan_native(game: &mut Game, pid: usize) {
    if game.sends_no_aid_gift(pid) {
        return;
    }
    // EXPERIMENT ONLY: one line a turn for each running Aid Request.
    if std::env::var("CIVVIS_EXP_AIDDIAG").is_ok() {
        let item = Item::Project {
            project: crate::name!("send_aid"),
        };
        for running in game.aid_requests.iter() {
            if running.ends <= game.turn {
                continue;
            }
            let Some(target) = running.target else { continue };
            let cities = game.player_city_ids(pid);
            let can = cities
                .iter()
                .filter(|cid| game.can_produce(pid, **cid, &item))
                .count();
            let heads = cities
                .iter()
                .filter(|cid| game.cities[*cid].queue.first() == Some(&item))
                .count();
            let rival = running
                .scores
                .iter()
                .filter(|(seat, _)| **seat != pid)
                .map(|(_, score)| *score)
                .fold(0.0, f64::max);
            let table = game
                .players
                .iter()
                .filter(|player| player.is_major())
                .map(|player| player.civ.as_str())
                .collect::<Vec<_>>()
                .join("+");
            eprintln!(
                "AIDDIAG seed={} turn={} pid={} target={} left={} admitted={} members={} met={} war={} ours={:.0} rival={:.0} gold={:.0} cities={} can={} heads={}",
                table, game.turn, pid, target, running.ends - game.turn,
                running.admits(pid), running.members.len(),
                game.has_met(pid, target), game.is_at_war(pid, target),
                running.scores.get(&pid).copied().unwrap_or(0.0), rival,
                game.players[pid].gold, cities.len(), can, heads
            );
        }
    }
    let Some(running) = game
        .aid_requests
        .iter()
        .filter(|running| running.ends > game.turn && running.admits(pid))
        .min_by_key(|running| running.ends)
    else {
        return;
    };
    let Some(target) = running.target else {
        return;
    };
    if running.ends <= game.turn {
        return;
    }
    let turns_left = i64::from(running.ends - game.turn);
    let project_finishes = game.player_city_ids(pid).into_iter().any(|cid| {
        let Some(item @ Item::Project { project }) = game.cities[&cid].queue.first() else {
            return false;
        };
        if project != "send_aid" {
            return false;
        }
        let production =
            game.city_yields(cid).production * game.item_prod_mult(pid, cid, Some(item));
        let remaining = game.item_remaining_cost_for_city(pid, cid, item);
        production.is_finite()
            && production > 0.0
            && remaining.is_finite()
            && (remaining / production).ceil() <= turns_left as f64
    });
    let opportunities = [Opportunity {
        kind: &running.kind,
        target: target as i64,
        turns_left,
        begun: true,
        member: target != pid && game.players[pid].alive && game.players[pid].is_major(),
        ours: Some(running.scores.get(&pid).copied().unwrap_or(0.0)),
        leader: Some(
            running
                .scores
                .iter()
                .filter(|(seat, _)| **seat != pid)
                .map(|(_, score)| *score)
                .fold(0.0, f64::max),
        ),
        peaceful_met_target: game
            .players
            .get(target)
            .is_some_and(|p| p.alive && p.is_major())
            && game.has_met(pid, target)
            && !game.is_at_war(pid, target),
        // The engine has no refusal: every recipient takes the least gift.
        cold: false,
        project_finishes,
    }];
    let Some((_, amount)) = choose(game.players[pid].gold, &opportunities) else {
        return;
    };
    // Log an ordinary action, not a direct treasury mutation. Native execution
    // and live transport own acceptance and the resulting competition score.
    let _ = game.apply(
        pid,
        &Action::Trade {
            player: target,
            offer: Box::new(DealItems {
                gold: amount as f64,
                ..Default::default()
            }),
            request: Box::default(),
        },
    );
}

#[cfg(test)]
mod tests;
