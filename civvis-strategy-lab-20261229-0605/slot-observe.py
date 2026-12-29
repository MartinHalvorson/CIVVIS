from pathlib import Path
root=Path('slot-trace/src')
p=root/'ai/advanced/competitive_economy.rs'
s=p.read_text();a='''        let opens_slot = if self.rival_rules_frozen {'''
assert s.count(a)==1
s=s.replace(a,'''        let before=g.city_specialty_district_count(city);
        let after=Self::occupied_specialty_slots(g,city);
        if !self.rival_rules_frozen && ((before>=capacity)!=(after==capacity)) {
            eprintln!("SLOT {} {} {} {} {} {} {} {} {} {} {} {}",g.turn,pid,city.id,city.pop,capacity,before,after,city.food,g.growth_cost(city.pop),yields.food,yields.production,yields.gold);
        }
        let opens_slot = if self.rival_rules_frozen || std::env::var_os("SLOT_OLD").is_some() {''')
p.write_text(s)
p=root/'bin/gene_screen/readings.rs';s=p.read_text();a='''        test_observe(game);''';assert s.count(a)==1
s=s.replace(a,a+'''
        for &who in &self.seating.measured {
            let t=game.turn;
            let active=game.routes.iter().filter(|r|r.owner==who).map(|r| {
              let y=game.trade_route_yields(who,r.dest);
              (r.origin,r.dest,r.ends,y.food,y.production,y.gold)
            }).collect::<Vec<_>>();
            let traders=game.units.values().filter(|u|u.owner==who && u.kind=="trader").map(|u|(u.id,u.pos)).collect::<Vec<_>>();
            let cities=game.player_city_ids(who).into_iter().map(|id| {
               let c=&game.cities[&id];
               (id,c.pos,c.name.clone(),c.pop,c.food,game.city_specialty_district_count(c),c.owned_tiles.iter().filter_map(|pos|game.map.get(*pos)?.district_foundation.as_ref())
               .filter(|foundation|game.rules.districts[foundation.district].specialty).count())
            }).collect::<Vec<_>>();
            eprintln!("BOARD {}",serde_json::json!({"turn":t,"seat":who,"active":active,"traders":traders,"cities":cities}));
        }''')
p.write_text(s)
