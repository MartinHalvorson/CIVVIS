# does the "+N% from Modifiers" line of Victoria's cities fit 10% a step?
import json,sys,re,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
st=y.load_states(S+'logs/'+rank['VICTORIA_ALT'][1]); C=collections.Counter(); ex={}
for t in sorted(st):
    for c in st[t]['cities']:
        src=json.dumps(c.get('yield_sources') or {}); b=json.dumps(c.get('buildings') or [])
        steps=('WORKSHOP' in b)+('BUILDING_FACTORY' in b)+('POWER_PLANT' in b)
        ys=(c.get('yield_sources') or {}); pr=ys.get('production') or ys.get('YIELD_PRODUCTION') or ''
        m=re.findall(r"([+-]\d+(?:\.\d+)?)\([^)]*\) from Modifiers",str(pr)); k=(steps,tuple(m)); C[k]+=1; ex.setdefault(k,(t,c.get('name'),str(pr)[:200]))
for k,v in sorted(C.items(),key=str): print(v,k,ex[k])
