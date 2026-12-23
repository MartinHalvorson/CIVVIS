import json,glob,collections,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
c=collections.Counter(); att=collections.Counter(); rel=collections.Counter(); seq=collections.defaultdict(list); terms=collections.Counter()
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
        if 'Wars of Religion:' in a: att['ours']+=1
        for v in st.get('rivals') or []:
            us=[u for u in v.get('units') or [] if (u['x'],u['y'])==(x,y) and u.get('combat',0)>0]
            if not us: continue
            named='from Cyber Warfare' in d
            city=any((q.get('x'),q.get('y'))==(x,y) for q in v.get('cities') or [])
            cls=(us[0].get('class') or '').replace('PROMOTION_CLASS_','')
            c[cls,'embarked' if us[0].get('embarked') else '','city' if city else '',named]+=1
            seq[run,v['player']].append((e['turn'],v.get('government'),named))
            if named: rel[json.dumps({k:v.get(k) for k in v if 'relig' in k or 'belief' in k})[:160], str({k:st.get(k) for k in st if 'relig' in k})[:120]]+=1
print([ (k,v) for k,v in sorted(c.items(),key=str) if k[3]]); print('unnamed',sum(v for k,v in c.items() if not k[3])); print(att); 
for k,v in rel.most_common(12): print(v,k)
hit=collections.Counter(); hit2=collections.Counter()
for k,rows in seq.items():
    last=None
    for t,g,n in rows:
        hit[bool(last and last[1]==g and last[2]),n]+=1; hit2[bool(last and last[2]),n]+=1; last=(t,g,n)
print('same gov',hit,'any gov',hit2)
