from pathlib import Path
p=Path('board-study/src/ai/advanced/competitive_economy.rs');s=p.read_text()
old='''        g.player_city_ids(pid)
            .into_iter()
            .any(|cid| {
                let Some(item @ Item::Unit { unit }) = g.cities[&cid].queue.first() else {'''
assert s.count(old)==1
s=s.replace(old,'''        if self.science_times_serfdom(g,pid)
            && self.gold_buys_the_backlog_builder
            && std::env::var("EXPERIMENT_CIVIC_PATH").as_deref()==Ok("purchase")
            && g.policy_change_cost(pid)==0.0 && !g.at_war_with_a_major(pid) {
            use crate::ai::BasicAi;
            let cities=g.player_city_ids(pid);
            let budget=g.players[pid].gold-self.purchase_upkeep_floor(g,pid,0.0)-self.watched_capital_defender_reserve(g,pid);
            let item=Item::Unit{unit:crate::name!("builder")};
            let owned=g.player_unit_ids(pid).into_iter().filter(|uid|g.units[uid].kind=="builder").count();
            let held=owned+cities.iter().filter(|cid|g.cities[cid].queue.contains(&item)).count();
            if budget>0.0 && held<cities.len().div_ceil(2)
                && held<BasicAi::unimproved_worked_tiles(g,pid).div_ceil(3)
                && cities.into_iter().any(|cid|{
                    let c=&g.cities[&cid];
                    (c.last_attacked==0 || g.turn.saturating_sub(c.last_attacked)>4)
                        && g.can_produce(pid,cid,&item)
                        && !g.purchase_is_blocked(cid,&item)
                        && g.unit_purchase_cost(pid,cid,"builder","gold").is_some_and(|price|price<=budget)
                        && BasicAi::unimproved_worked_tiles_in(g,pid,cid)>0
                }) { return Some("serfdom"); }
        }
'''+old)
p.write_text(s)
