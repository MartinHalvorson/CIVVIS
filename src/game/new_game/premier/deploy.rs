//! Put a recorded force on its actual plots. Moving a generated army
//! afterwards would reveal terrain and could award a discovery twice.
use super::*;

impl Game {
    pub(in crate::game::new_game) fn recorded_deployment(
        &mut self,
        starts: &[Pos],
        minors: Vec<(Pos, String)>,
        armies: &[Vec<(Name, Pos)>],
    ) -> Result<(), String> {
        for (seat, &pos) in starts.iter().enumerate() {
            let expected = self.player_unit_replacement(seat, crate::name!("warrior"));
            if armies[seat][0].0 != expected {
                return Err(format!("wrong starting unit for major seat {seat}"));
            }
            self.arming_no_city(seat, |g| {
                g.spawn_unit("settler", seat, pos);
                g.spawn_unit(&expected, seat, armies[seat][0].1);
            });
            self.reveal(seat, pos, 3);
        }
        for (pos, name) in minors {
            let pid = self.players.len();
            let (soldiers, founder) = match armies[pid].as_slice() {
                [a, b] => ([a, b], false),
                [a, b, (kind, at)] if *kind == "settler" && *at == pos => ([a, b], true),
                _ => return Err("unexpected city-state opening".into()),
            };
            if soldiers.iter().any(|(kind, _)| *kind != "warrior") {
                return Err("unexpected city-state soldier".into());
            }
            self.players.push(Player::new(pid, &name, true));
            let city = (!founder).then(|| self.found_city_for(pid, pos, Some(name)));
            self.arming_no_city(pid, |g| {
                if founder {
                    g.deal_minor_settler(pid, pos);
                }
                for (kind, plot) in soldiers {
                    g.spawn_unit(kind, pid, *plot);
                }
            });
            if let Some(cid) = city {
                self.grant_starting_buildings(cid);
            }
        }
        Ok(())
    }
}
