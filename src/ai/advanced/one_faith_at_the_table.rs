//! Beside a person the computer seats leave Religion to the one that plays for
//! it (2026-12-27).
//!
//! The lobby deals one computer seat Diplomacy, one Religion and the rest
//! Culture ([`AdvancedAi::split_opening`]). The Culture and Diplomacy seats still
//! raced for a Prophet, for the beliefs, and founded a religion in 60 to 80 games
//! of 100. The Religion seat leaves its race once a rival it has met holds to a
//! faith of its own. So the table spoiled its own crusade: in six-player games it
//! was still played for at the end in 84 of 520, and won 6.
//!
//! With the rule the other seats found no religion, and the Religion seat plays
//! its race to the end. A strong person was stood in for by a seat with King's
//! bonuses that nobody else had, every victory open, on the same maps:
//!
//! TABLE
//!
//! With only one founder of their own the seats turn sooner to the person's
//! faith: a strong Religion player won 12 of 24 games, 10 before. So they answer
//! that faith as they do a stronger founder's (`table_guards_its_faith`): no
//! friendship with the person, soldiers at home against the Missionaries, and
//! war at the first city that turns. With that it was 2.
//!
//! Only beside one person. In a game among computers a seat that founds nothing
//! hands the game to another, and more people were not tried. With Religion
//! closed, in teams, where no computer seat is dealt Religion and on a live
//! Civilization VI board nothing changes. A seat with a religion already keeps
//! it.

use super::*;

impl AdvancedAi {
    /// Whether one person is at the table and one of the computer seats was dealt
    /// Religion. Asked once, when the seats open.
    pub(super) fn a_computer_plays_for_religion(g: &Game, pid: usize) -> bool {
        let majors = || g.players.iter().filter(|p| p.is_major());
        std::env::var_os("HX_NORULE").is_none()
            && g.victory_conditions.religious
            && !g.is_human_seat(pid)
            && Self::rivals_without_teams(g, pid).is_some_and(|rivals| rivals > 1)
            && !super::battle_planner::mirrored_board(g, pid)
            && majors().filter(|p| g.is_human_seat(p.id)).count() == 1
            && majors()
                .filter(|p| p.alive && !g.is_human_seat(p.id))
                .any(|p| {
                    Self::split_opening(g, p.id, majors().count()) == Some(VictoryTarget::Religion)
                })
    }

    /// Whether this seat leaves the Great Prophets to the seat that plays for
    /// Religion.
    pub(super) fn leaves_the_prophets(&self, g: &Game, pid: usize) -> bool {
        self.table_has_one_faith
            && g.players[pid].religion.is_none()
            && self.victory_target != Some(VictoryTarget::Religion)
    }

    /// Whether `rival` is the person beside such a table and has founded a
    /// religion. The seats answer it as they do a stronger founder's
    /// ([`AdvancedAi::meets_the_converter_early`]).
    pub(super) fn is_the_persons_faith(&self, g: &Game, rival: usize) -> bool {
        self.table_has_one_faith && g.is_human_seat(rival) && g.players[rival].religion.is_some()
    }

    /// SCRATCH HX_FLOG: the Religion seat's race, a line a turn.
    pub(super) fn hx_flog(&self, g: &Game, pid: usize, offensive: bool, reserve: f64) {
        if std::env::var_os("HX_FLOG").is_none()
            || !self.table_has_one_faith
            || self.victory_target != Some(VictoryTarget::Religion)
        {
            return;
        }
        let Some(faith) = g.players[pid].religion.as_deref() else { return; };
        let mut kinds = std::collections::BTreeMap::<String, (usize, i32)>::new();
        for uid in g.player_unit_ids(pid) {
            let u = &g.units[&uid];
            if u.religion.is_some() {
                let e = kinds.entry(u.kind.to_string()).or_default();
                e.0 += 1;
                e.1 += u.charges;
            }
        }
        let rivals: Vec<String> = g.players.iter().filter(|p| p.is_major() && p.alive && p.id != pid).map(|p| {
            let cities = g.player_city_ids(p.id);
            let ours = cities.iter().filter(|c| g.city_religion(&g.cities[c]) == Some(faith)).count();
            format!("{}{}{}{}:{}/{}", p.id, if g.is_human_seat(p.id) {"H"} else {""}, if p.religion.is_some() {"r"} else {""}, if g.is_at_war(pid, p.id) {"!"} else {""}, ours, cities.len())
        }).collect();
        let price = |kind: &str| g.player_city_ids(pid).into_iter().filter_map(|c| g.unit_purchase_cost(pid, c, kind, "faith")).fold(f64::INFINITY, f64::min);
        for uid in g.player_unit_ids(pid) {
            let u = &g.units[&uid];
            if u.religion.is_none() || u.charges == 0 { continue; }
            let mut near: Vec<(i32, String)> = g.cities.values().filter(|c| c.owner != pid && g.city_religion(c) != Some(faith)).map(|c| {
                let d = g.wdist(u.pos, c.pos);
                (d, format!("{}{}@{:?}d{}{}", c.owner, if g.is_at_war(pid, c.owner) {"!"} else {""}, c.pos, d, if g.path_to(uid, c.pos).is_some() {"p"} else {""}))
            }).collect();
            near.sort();
            eprintln!("FU {} t{} {} {} {:?} hp{} ch{} emb{} | {}", crate::game::HX_TRUE_SEED.get(), g.turn, uid, u.kind, u.pos, u.hp, u.charges, g.map.tiles.get(&u.pos).is_some_and(|t| g.rules.is_water(t)) as u8, near.iter().take(3).map(|x| x.1.clone()).collect::<Vec<_>>().join(" "));
        }
        let has = |t: &str| g.players[pid].techs.iter().any(|x| x.as_str() == t) as u8;
        eprintln!("FLOG {} t{} p{} S{}C{} off{} faith {:.0} res {:.0} ap {:.0} mi {:.0} {:?} | {}", crate::game::HX_TRUE_SEED.get(), g.turn, pid, has("shipbuilding"), has("cartography"), offensive as u8, g.players[pid].faith, reserve, price("apostle"), price("missionary"), kinds, rivals.join(" "));
    }

    pub(super) fn has_met_the_persons_faith(&self, g: &Game, pid: usize) -> bool {
        g.human_seats
            .iter()
            .any(|&rival| g.has_met(pid, rival) && self.is_the_persons_faith(g, rival))
    }
}

#[cfg(test)]
mod tests;
