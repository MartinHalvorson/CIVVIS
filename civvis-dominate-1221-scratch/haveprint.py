# adds HAVE: what each full civilization's cities hold, as JSON, at round turns
import sys
p=sys.argv[1]+'/src/game/barbarians.rs'; s=open(p).read()
a="        self.barbarian_scout_phase(bpid);\n"; assert s.count(a)==1
s=s.replace(a,a+'''        if [20, 40, 60, 80, 100].contains(&self.turn) {
            for p in self.players.iter().filter(|p| p.is_major()) {
                let cs: Vec<u32> = self.cities.values().filter(|c| c.owner == p.id).map(|c| c.id).collect();
                if cs.is_empty() { continue; }
                let mut b: BTreeMap<String, u32> = BTreeMap::new();
                let mut y = Yields::default();
                let mut pop = 0;
                let mut pops = vec![];
                for c in &cs {
                    let c = &self.cities[c];
                    pop += c.pop; pops.push(c.pop);
                    for k in &c.buildings { *b.entry(format!("b:{k}")).or_default() += 1; }
                    for (k, _) in c.wonders.iter() { *b.entry(format!("w:{k}")).or_default() += 1; }
                    for (k, _) in c.districts.iter() { *b.entry(format!("d:{k}")).or_default() += 1; }
                    { let q = self.city_yields(c.id); y.culture += q.culture; y.science += q.science; y.production += q.production; y.gold += q.gold; y.faith += q.faith; y.food += q.food; }
                }
                for w in &p.great_work_pieces { *b.entry(format!("g:{}", w.kind)).or_default() += 1; }
                let policies: Vec<String> = p.policies.iter().map(|x| x.to_string()).collect();
                eprintln!("HAVE {}", serde_json::json!({"seed": self.seed, "pid": p.id, "turn": self.turn, "cities": cs.len(), "pop": pop, "pops": pops, "culture": y.culture, "science": y.science, "production": y.production, "gold": y.gold, "faith": y.faith, "food": y.food, "have": b, "policies": policies, "government": p.government, "leader": p.civ}));
            }
        }
''')
open(p,'w').write(s)
