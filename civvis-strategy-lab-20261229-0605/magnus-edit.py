from pathlib import Path
before=Path('guard-pre/src/ai/advanced');target=Path('magnus-probe/src/ai/advanced')
def edit(file,patch):
 p=target/file;src=(before/file).read_text()
 for a,b in patch:
  assert src.count(a)==1,(file,a)
  src=src.replace(a,b)
 p.write_text(src)
m='    pub(super) fn advanced_trader_step('
n='''                TraderDeparture::To(city) => {
                    return g'''
p='''                TraderDeparture::To(city) => {
                    if !g.host_unit_facts.contains_key(&uid) {
                        if let Some(to)=self.experimental_magnus_origin(g,pid,uid,origin,city,strategy,false) {
                            if g.apply(pid,&Action::TransferTrader { unit: uid, city: to }).is_ok() {
                                think!(self.journal(), Economy, Decision,
                                    "Move Trader {} to {} from {}", uid, to, origin;
                                    "magnus-origin-trial: one turn in transit, then a route back");
                                return true;
                            }
                        }
                    }
                    return g'''
edit('units.rs',[(m,Path('transfer-experiment.rs').read_text()+m),(n,p)])
a='return self.production_city_calls_the_trader(g, pid, current, here, strategy);'
b='''return self.production_city_calls_the_trader(g, pid, current, here, strategy).or_else(|| self.experimental_magnus_origin(g,pid,uid,current,proposed_destination,strategy,true));'''
edit('science_trade.rs',[(a,b)])
f=target/'units.rs'
s=f.read_text()
a="""return g
                        .apply(pid, &Action::TradeRoute { unit: uid, city })
                        .is_ok();"""
b="""let sent = g.apply(pid, &Action::TradeRoute { unit: uid, city }).is_ok();
                    if sent && !g.host_unit_facts.contains_key(&uid) && !self.rival_rules_frozen {
                        think!(self.journal(), Economy, Decision,
                            "Sent Trader {} to {} from {}", uid, city, origin;
                            "magnus-departure-observation: route applied");
                    }
                    return sent;"""
assert s.count(a)==1
f.write_text(s.replace(a,b))
