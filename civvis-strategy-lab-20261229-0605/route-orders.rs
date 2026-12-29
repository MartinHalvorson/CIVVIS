fn inspect_economy(lab:&str,g:&Game,who:usize) {
    use std::io::Write;
    use serde_json::json;
    let runners=g.units.values().filter(|u|u.owner==who && u.kind=="trader").map(|u|(u.id,u.pos,u.moves_left)).collect::<Vec<_>>();
    let active=g.routes.iter().filter(|r|r.owner==who).map(|r|(r.origin,r.dest,r.ends)).collect::<Vec<_>>();
    let cities=g.player_city_ids(who).into_iter().map(|id| {
       let c=&g.cities[&id]; (id,c.pos,c.name.clone(),c.pop,c.food)
    }).collect::<Vec<_>>();
    use civvis::game::Action;
    let mut ends = 0u32;
    let mut orders = vec![];
    for (i, (pid, action)) in g.log.iter().rev().enumerate() {
        if *pid != who {continue;}
        match action {
            Action::EndTurn => { ends+=1; if ends>1 {break;} },
            Action::TransferTrader {unit,city} => orders.push((g.log.len()-i, "move", *unit, *city)),
            Action::TradeRoute {unit,city} => orders.push((g.log.len()-i, "sent", *unit, *city)),
            _=>{}
        }
    }
    orders.reverse();
    let row=json!({"orders":orders,"logged":g.log.len(),"seed":g.seed,"turn":g.turn,"seat":who,"traders":runners,"active":active,"cities":cities});
    let path=format!("{lab}/{}-{who}.jsonl",g.seed);
    let mut out=std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    writeln!(&mut out,"{row}").unwrap();
}
