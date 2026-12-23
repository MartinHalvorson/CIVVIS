import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
src=open(S+'barb.py').read(); exec(src[src.index('def nb'):src.index('c=collections')])
c={'minor':collections.Counter(),'barb':collections.Counter()}; mem=collections.defaultdict(collections.Counter); shown=0; cnt=collections.Counter()
for f in glob.glob(S+'logs/*/events.jsonl'):
    st=None; raw=None; seen={'minor':False,'barb':False}
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None or e.get('verb')!='ATTACK': continue
        st=st or json.loads(raw); p=e.get('preview') or {}
        if p.get('defender_total_strength') is None: continue
        d=json.dumps(p.get('defender_modifier_text') or {}); x,y=e['x'],e['y']; m=re.search(r'\+(\d+) Support',d); n=int(m[1]) if m else 0
        has=lambda cs: any('MILITARY_TRADITION' in str(q) for q in (cs or []))
        rv=st.get('rivals') or []; them=0
        for v in rv:
            l=[v[k] for k in v if 'civic' in k and isinstance(v[k],list)]
            if not shown: shown=1; print([ (k,type(v[k]).__name__) for k in v if 'civic' in k or 'tech' in k])
            them+=any(has(q) for q in l)
        known=them+has(st.get('civics')); share=2*known>=len(rv)+1
        groups=[('barb',st.get('hostiles') or [])]+[('minor',v.get('units') or []) for v in st.get('minors') or []]
        for who,us in groups:
            us=[u for u in us if u.get('combat',0)>0]
            if not any((u['x'],u['y'])==(x,y) for u in us): continue
            near=[u for u in us if (u['x'],u['y']) in nb(x,y)]; ash=[u for u in near if not u.get('embarked')]
            if n and n!=2*len(near): cnt[who,len(near),len(ash),n]+=1
            if near:
                c[who]['named' if n else 'not','half of known' if share else 'fewer']+=1
                mem[who][(share or seen[who]),bool(n)]+=1
            if n: seen[who]=True
print(c); print('with memory of an earlier named one',dict(mem)); print('count differs',cnt)
