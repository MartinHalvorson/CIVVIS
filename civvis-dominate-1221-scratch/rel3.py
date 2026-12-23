# rule candidates against all previews; for rivals' card use memory of the last preview (same government)
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
seq=collections.defaultdict(list); T=collections.Counter()
for f in glob.glob(S+'logs/*/events.jsonl'):
    run=f.split('/')[-2]; st=None; raw=None
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line or '"kind":"state"' in line: raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None: continue
        st=st or json.loads(raw)
        p=e.get('preview') or {}; d=json.dumps(p.get('defender_modifier_text') or {}); a=json.dumps(p.get('attacker_modifier_text') or {})
        x,y=e.get('x'),e.get('y')
        cs=st.get('cities') or []; c=collections.Counter(q.get('religion') for q in cs if q.get('religion')); om=[r for r,n in c.items() if 2*n>len(cs)]; om=om[0] if om else None
        fo={r['type']:r['founder'] for r in st.get('religions') or []}; of=st.get('founded_religion')
        for v in st.get('rivals') or []:
            us=[u for u in v.get('units') or [] if (u['x'],u['y'])==(x,y) and u.get('combat',0)>0]
            if not us or us[0].get('embarked'): continue
            tm=v.get('religion'); tf=[r for r,n in fo.items() if n==v['player']]; tf=tf[0] if tf else None
            def ap(o,t): return o is not None and t is not None and o!=t
            rules={'founded only':ap(of,tf),'majority only':ap(om,tm),'founded first':ap(of or om,tf or tm),'majority first':ap(om or of,tm or tf)}
            named='Wars of Religion:' in d
            seq[run,v['player']].append((e['turn'],v.get('government'),named,rules,(of,om,tf,tm)))
            for who,on,n in(('our card','POLICY_WARS_OF_RELIGION' in (st.get('policies') or []),'Wars of Religion:' in a),('Philip','SPAIN' in (v.get('civ') or ''),'"+5 [ICON_Strength] Combat Strength vs. civilizations following another' in d)):
                if on:
                    for k,r in rules.items(): T[who,k,'right' if r==n else 'wrong']+=1
for k,v in sorted(T.items()): print(v,k)
# a named bonus must have the rule true
for k in('founded only','majority only','founded first','majority first'):
    print(k,'named with rule false',sum(1 for r in seq.values() for x in r if x[2] and not x[3][k]))
print('flips')
for key,rows in seq.items():
    last=None
    for r in rows:
        if last and last[1]==r[1] and last[2]!=r[2]: print(key,last[0],last[2],'->',r[0],r[2],r[4],{k:v for k,v in r[3].items()} if len(set(r[3].values()))>1 else r[3]['founded first'])
        last=r
# split: rows where the two orders disagree
print('disagree',collections.Counter((x[2]) for r in seq.values() for x in r if x[3]['founded first']!=x[3]['majority first']))
