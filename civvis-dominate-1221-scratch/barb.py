import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
def nb(x,y):
    return [(x-1,y),(x+1,y)]+([(x-1,y-1),(x,y-1),(x-1,y+1),(x,y+1)] if y%2==0 else [(x,y-1),(x+1,y-1),(x,y+1),(x+1,y+1)])
c=collections.Counter(); byt=collections.defaultdict(collections.Counter); k0=None; mt=collections.Counter()
for f in glob.glob(S+'logs/*/events.jsonl'):
    st=None; raw=None
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None: continue
        st=st or json.loads(raw)
        p=e.get('preview') or {}; d=json.dumps(p.get('defender_modifier_text') or {}); x,y=e.get('x'),e.get('y')
        hs=[u for u in st.get('hostiles') or [] if u.get('combat',0)>0]
        me=[u for u in hs if (u['x'],u['y'])==(x,y)]
        if not me: continue
        if k0 is None: k0=1; print({k:me[0][k] for k in me[0]})
        near=[u for u in hs if (u['x'],u['y']) in nb(x,y)]
        m=re.search(r'\+(\d+) Support',d); n=int(m[1]) if m else 0
        land=[u for u in near if bool('NAVAL' in (u.get('class') or ''))==bool('NAVAL' in (me[0].get('class') or ''))]
        c[len(land),n,'ranged' if 'RANGE' in e.get('verb','') else 'melee']+=1
        if len(land)>=1: byt[min(e['turn']//10*10,80)][n>0, 'ranged' if 'RANGE' in e.get('verb','') else 'melee']+=1
for k,v in sorted(c.items(),key=str): print(v,'near,support',k)
for t in sorted(byt): print(t,dict(byt[t]))
