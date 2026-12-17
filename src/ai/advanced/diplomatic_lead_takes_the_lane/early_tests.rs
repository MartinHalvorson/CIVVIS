use super::*;

fn early_lead(players: usize) -> Game {
    let mut g = Game::new_full(players, 48, 32, 51_204, 250, 0, false);
    for pid in 0..players {
        g.current = pid;
        let unit = g
            .player_unit_ids(pid)
            .into_iter()
            .find(|uid| g.units[uid].kind == "settler")
            .unwrap();
        g.apply(pid, &crate::game::Action::FoundCity { unit })
            .unwrap();
        if pid != 0 {
            g.record_contact(0, pid);
        }
    }
    g.current = 0;
    g.turn = 92;
    g.players[0].dvp = 6;
    g.players[1].dvp = 4;
    g
}
