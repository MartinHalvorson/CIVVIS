from market_deals import *
import stations as st
r=d/'evidence/market'
cases=m.load(r/'games.json')
def dump(p,x):
 (r/p).write_text(json.dumps(x,sort_keys=True,separators=(',',':'))+'\n')
dump('buys.json',{t:list(st.deals(m.load(d/'deals'/t)))for t in cases})
checks={}
for t in st.TURNS:
 arms={}; ids=set()
 for a in st.ARMS:
  x=m.load(d/'market/decisions/decider'/f'{st.CASE}-{t}-{a}.json')
  arms[a]=st.orders(x['q'])
  ids.add(x['line'])
 assert len(ids)==1
 checks[str(t)]=[ids.pop(),arms]
dump('case.json',checks)
print(m.load(r/'buys.json')[st.CASE])
