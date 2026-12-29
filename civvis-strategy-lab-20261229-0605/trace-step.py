from pathlib import Path
root=Path('board-study')/'src'
def update(name,func):
 p=root/name
 origin=p.with_suffix('.beforetrace')
 if not origin.exists():origin.write_bytes(p.read_bytes())
 p.write_text(func(origin.read_text()))
def step(s):
 s=s.replace('g.seed==1862925000 && std::env::var_os("WALK_TRACE").is_some() && (109..=121).contains(&g.turn) && [925,1035,1293].contains(&uid)','pid == 5 && (108..=122).contains(&g.turn) && std::env::var_os("WALK_TRACE").is_some()')
 s=s.replace('g.seed==1862925000 && std::env::var_os("WALK_TRACE").is_some() && pid==5 && (109..=121).contains(&g.turn)','pid == 5 && (108..=122).contains(&g.turn) && std::env::var_os("WALK_TRACE").is_some()')
 s=s.replace('g.clone().route_preview(uid,pos));','g.route_preview(uid,pos));\n            eprintln!("CHECK t{} uid{} delegate {:?} repair_owner {:?} direct {:?} linked {:?}",g.turn,uid,self.planning_strategic_repair_delegate(g,pid,pos),g.repairable_improvement_owner(pos),g.route_step(uid,pos,0),g.units[&uid].linked_to);')
 return s
def apply(s):
 a=s.index('        if self.seed==1862925000 && std::env::var_os("WALK_TRACE")')
 b=s.index('        match action {',a)
 return s[:a]+'''        if pid==5 && (108..=122).contains(&self.turn) && std::env::var_os("WALK_TRACE").is_some() {
          if let Action::Move{unit,to} | Action::MoveTo{unit,to} = action {
              if let Some(u)=self.units.get(unit).filter(|u|u.kind=="builder"){
                eprintln!("MOVE t{} uid{} {:?} left {:.1} to {:?} {:?}",self.turn,unit,u.pos,u.moves_left,to,self.seed==1862925000);
              }
          }
        }

'''+s[b:]
def build(s):
 a=s.index('        if let Some(acted) = self.builder_support_step')
 b=s.index('        let mut here = self.worthwhile_improvements',a)
 x=s[a:b]
 import re
 x=re.sub(r'if let Some\(acted\) = self\.(\w+)\((.*?)\) \{\n(\s*)return acted;',lambda m:m[0].replace('return acted;',f'if watch {{ eprintln!("STEP t{{}} uid{{}} {m[1]} {{}}",g.turn,uid,acted); }} return acted;'),x)
 x=x.replace('if stepped {','if stepped { if watch {eprintln!("STEP t{} uid{} project or charge",g.turn,uid);}')
 x='''        let watch=pid==5 && (108..=122).contains(&g.turn) && std::env::var_os("WALK_TRACE").is_some();
        if watch { eprintln!("START t{} uid{} at {:?} moves {} prev {:?} repair here {:?}",g.turn,uid,g.units[&uid].pos,g.units[&uid].moves_left,self.builder_targets.get(&uid),g.repairable_improvement_owner(g.units[&uid].pos));}
'''+x+'''        if watch {eprintln!("STEP t{} uid{} ordinary",g.turn,uid);}
'''
 return s[:a]+x+s[b:]
update('ai/advanced/builders/native_strategic_repair.rs',step)
update('ai/advanced/builders.rs',build)
update('game/actions/apply.rs',apply)
