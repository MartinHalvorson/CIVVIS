from pathlib import Path
import os,sys,json,subprocess
home=Path(os.environ['LAB'])
source=Path('/Users/civvis/civvis-order-luxury-requests-62dd')/'src/bin/civvis_orders/resource_asks.rs'
s=source.read_text();s=s[s.index('pub(super) fn order_luxury_round'):s.index('/// `luxury-asks-pay-in-strategics`: no spare')].replace('pub(super) fn','fn')
stub='''use std::io::{self,BufRead};
struct Order {subject:Option<i64>}
mod mirror {
    pub struct StateSnapshot {pub rivals:Vec<StateRival>}
    pub struct StateRival {pub player:usize,pub tradeable_luxuries:Option<Vec<String>>,pub luxury_asks_unpriced:bool}
}
'''
app='''
fn main(){
for line in io::stdin().lock().lines(){
 let mut asks=Vec::new();let mut rivals=Vec::new();
 for part in line.unwrap().split_whitespace(){
  let mut items=part.split('/');
  let p:usize=items.next().unwrap().parse().unwrap();
  let unpriced=items.next()==Some("1");
  let menu=items.next().unwrap().split(',').filter(|s|!s.is_empty()).map(String::from).collect();
  rivals.push(mirror::StateRival{player:p,tradeable_luxuries:Some(menu),luxury_asks_unpriced:unpriced});
  asks.push(Order{subject:Some(p as i64)});
 }
 order_luxury_round(&mirror::StateSnapshot{rivals},&mut asks);
 println!("{}",asks.iter().map(|a|a.subject.unwrap().to_string()).collect::<Vec<_>>().join(" "));
}
}'''
path=home/'round.rs'
if not path.exists() or path.read_text()!=stub+s+app:
 path.write_text(stub+s+app);subprocess.run(['nice','-n','15','rustc','--edition=2021',str(path),'-o',str(home/'round')],check=True)
def run(rows):
 def fmt(d):return ' '.join(str(k)+'/'+str(int(k in d.get('unpriced',[])))+'/'+','.join(d['menu'].get(k,[])) for k in d['old'])
 inputs=''.join(fmt(d)+'\n' for d in rows)
 lines=subprocess.run([str(home/'round')],input=inputs,text=True,capture_output=True,check=True).stdout.splitlines()
 assert len(lines)==len(rows)
 for d,line in zip(rows,lines):
  new=line.split()
  if 'new' in d:assert d['new']==new
  d['new']=new
  assert sorted(new)==sorted(d['old'])
