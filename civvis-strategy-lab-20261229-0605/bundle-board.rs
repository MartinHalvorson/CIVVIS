fn inspect_economy(lab:&str,g:&Game,who:usize) {
    use std::io::Write;
    use serde_json::json;
    let p=&g.players[who];
    let cities=g.player_city_ids(who).into_iter().map(|id|{
        let c=&g.cities[&id];
        let improved=c.owned_tiles.iter().filter_map(|&pos|{
            let t=g.map.get(pos)?;
            Some((pos,t.improvement?,t.pillaged,t.resource))
        }).collect::<Vec<_>>();
        json!({"cid":id,"pop":c.pop,"pos":c.pos,"queue":c.queue.first(),"prod":c.production,
            "buildings":c.buildings,"districts":c.districts,"improved":improved})
    }).collect::<Vec<_>>();
    let units=g.units.values().filter(|u|u.owner==who && u.kind=="builder")
        .map(|u|(u.id,u.pos,u.charges,u.moves_left)).collect::<Vec<_>>();
    use civvis::game::Action;
    let religions=g.players.iter().filter(|p| p.is_major()).map(|p| {
        let cities=g.player_city_ids(p.id).into_iter().map(|id| {
            let c=&g.cities[&id];
            (id, c.name.clone(), c.pop, g.city_religion(c))
        }).collect::<Vec<_>>();
        (p.id,&p.civ,p.alive,&p.religion,cities)
    }).collect::<Vec<_>>();
    let mut ends=0u32;
    let mut actions=Vec::new();
    for (pid, action) in g.log.iter().rev() {
        if *pid!=who {continue;}
        if matches!(action,Action::EndTurn) { ends+=1; if ends>1 {break;} }
        actions.push(format!("{action:?}"));
    }
    actions.reverse();
    let row=json!({"seed":g.seed,"turn":g.turn,"seat":who,"civ":p.civ,
        "gov":p.government,"civics":p.civics,"civic":p.civic,"policies":p.policies,
        "techs":p.techs,"research":p.research,"eurekas":p.boosted_techs,"inspirations":p.boosted_civics,"gold":p.gold,
        "builders":units,"nations":religions,"actions":actions,"cities":cities});
    let path=format!("{lab}/{}-{who}.jsonl",g.seed);
    let mut out=std::fs::OpenOptions::new().create(true).append(true).open(&path).unwrap();
    writeln!(&mut out,"{row}").unwrap();
}
