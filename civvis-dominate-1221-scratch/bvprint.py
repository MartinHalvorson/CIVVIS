# adds the BV probe (what each full civilization sees of Barbarians) to barbarians.rs in the scratch copy
import sys
p=sys.argv[1]+'/src/game/barbarians.rs'; s=open(p).read()
a="        self.barbarian_scout_phase(bpid);\n"; assert s.count(a)==1
s=s.replace(a,a+'''        if self.turn <= 100 {
            let mut heights = self.height_field();
            for p in self.players.iter().filter(|p| p.is_major()) {
                let cs: Vec<Pos> = self.cities.values().filter(|c| c.owner == p.id).map(|c| c.pos).collect();
                if cs.is_empty() { continue; }
                let sight = self.player_vision(&mut heights, p.id);
                let (mut near, mut so, mut sc) = (0, vec![], vec![]);
                for u in self.units.values().filter(|u| u.owner == bpid) {
                    let spec = &self.rules.units[u.kind];
                    if !self.sees(&sight, u.pos) || (spec.strength <= 0.0 && !spec.has_ranged_attack()) { continue; }
                    if ["scout", "skirmisher", "ranger", "spec_ops"].contains(&u.kind.as_str()) { sc.push(u.id.to_string()); continue; }
                    so.push(u.id.to_string());
                    if cs.iter().any(|c| self.wdist(*c, u.pos) <= 3) { near += 1; }
                }
                let land = self.map.tiles.values().filter(|t| !self.rules.is_water(t) && p.explored.contains(&t.pos)).count();
                // every plot a camp ever stood on that this player sees NOW, and whether one stands there
                let camps: Vec<String> = BVSITES.with(|m| m.borrow().iter().filter(|(g, c)| *g == self.seed && self.sees(&sight, *c)).map(|(_, c)| format!("{}_{}:{}:{}", c.0, c.1, cs.iter().map(|q| self.wdist(*q, *c)).min().unwrap(), u8::from(self.barb_camps.contains_key(c)))).collect());
                let j = |v: Vec<String>| if v.is_empty() { "-".to_string() } else { v.join(",") };
                eprintln!("BV {}/{} {} {} {} {} {} {}", self.seed, p.id, self.turn, near, j(so), j(sc), land, j(camps));
            }
            let mut any = TileBits::with_capacity(self.map.tiles.len());
            for p in self.players.iter().filter(|p| p.is_major()) { any.union_with(&self.player_vision(&mut heights, p.id)); }
            let (mut land, mut dark) = (0, 0);
            for (i, t) in self.map.tiles.values().enumerate() { if !self.rules.is_water(t) { land += 1; dark += usize::from(!any.contains(i)); } }
            eprintln!("CAMPS {} {} {} 0 {} {}", self.seed, self.turn, self.barb_camps.len(), dark, land);
        }
''')
a="        self.barb_camps.insert(pos, self.turn + 2);\n"; assert s.count(a)==1
s=s.replace(a,a+'''        eprintln!("CAMPNEW {} {} {}_{}", self.seed, self.turn, pos.0, pos.1);
        BVSITES.with(|m| m.borrow_mut().insert((self.seed, pos)));
''')
a="        self.remove_barbarian_camp(pos);\n        // `Improvements.DispersalGold`"; assert s.count(a)==1
s=s.replace(a,'''        eprintln!("CAMPGONE {} {} {}_{} {} {} {}", self.seed, self.turn, pos.0, pos.1, owner, if self.players[owner].is_major() { "major" } else { "state" }, kind.as_str());
'''+a)
s+='\nthread_local! { static BVSITES: std::cell::RefCell<std::collections::BTreeSet<(u64, Pos)>> = const { std::cell::RefCell::new(std::collections::BTreeSet::new()) }; }\n'
open(p,'w').write(s)
