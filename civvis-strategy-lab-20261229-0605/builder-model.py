from pathlib import Path
root=Path('board-study/src')
p=root/'ai/advanced/builders/native_strategic_repair.rs'
s=p.read_text()
a='.is_some_and(|step| self.base.path_move(g, pid, uid, step))'
b='''.is_some_and(|step| (std::env::var_os("EXPERIMENT_REPAIR_WAIT").is_some()
                      && self.base.waits_for_tomorrow(g, uid, step))
                      || self.base.path_move(g, pid, uid, step))'''
assert s.count(a)==2
s=s.replace(a,b)
a='''            crate::think!(self.journal(), Expansion, Decision,
                "Builder repairs pillaged {resource} improvement at zero charge cost";'''
b='''            if std::env::var_os("EXPERIMENT_REPAIR_WAIT").is_some() {
                let state=if current==pos {"REPAIRED"} else if self.base.is_waiting(g,uid) {"WAIT"} else {"WALK"};
                eprintln!("ACTUAL t{} p{} uid{} {} {:?} -> {:?} charges={} pillaged={} resource={}", g.turn,pid,uid,state,current,pos,g.units[&uid].charges,g.map.get(pos).unwrap().pillaged,resource);
            }
'''+a
assert s.count(a)==1
p.write_text(s.replace(a,b))
for fn in ['ai.rs','ai/advanced/campus_claims_the_free_slot.rs','ai/advanced/culture_theater_first.rs','ai/advanced/diplo_statue_harbor.rs']:
 p=root/fn;s=p.read_text()
 for k in ['item','campus']:
  a=f'g.item_cost_for(pid, &{k})'
  b=f'''(if std::env::var_os("EXPERIMENT_DISTRICT_BUDGET").is_some() {{
    (g.item_cost_for_city(pid, cid, &{k}) - g.item_invested_production(cid, &{k})).max(0.0)
    }} else {{ {a} }})'''
  if a in s:
   assert s.count(a)==1
   print(fn,k)
   s=s.replace(a,b)
 if fn=='ai.rs':
  a='''        (turns <= max_turns).then_some(item)'''
  b='''        if std::env::var_os("TRACE_BUDGET").is_some() && g.host_production_turns(cid,&item).is_none() {
           let p=g.city_yields(cid).production.max(0.5);
           let old=g.item_cost_for(pid,&item)/p;
           let new=(g.item_cost_for_city(pid,cid,&item)-g.item_invested_production(cid,&item)).max(0.0)/p;
           eprintln!("BUDGET {} {} {} {} {:.2} {:.2} {} {} {}",g.turn,pid,cid,family,old,new,max_turns,old<=max_turns,new<=max_turns);
        }
'''+a
  assert s.count(a)==1
  s=s.replace(a,b)
 p.write_text(s)
