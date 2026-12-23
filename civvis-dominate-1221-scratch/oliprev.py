# every logged preview on a rival's unit: class, government, embarked, on a city tile -> is Oligarchy named?
import json,glob,collections
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
c=collections.Counter(); seq=collections.defaultdict(list); amb=collections.Counter(); sizes=[]
for f in glob.glob(S+'logs/*/events.jsonl'):
    run=f.split('/')[-2]; st=None; raw=None
    for line in open(f,errors='replace'):
        if '"kind": "state"' in line[:4000] or '"kind":"state"' in line[:4000] or '"kind": "state"' in line:
            raw=line; st=None; continue
        if '"preview"' not in line: continue
        e=json.loads(line)
        if e.get('kind')!='preview' or raw is None: continue
        if st is None:
            st=json.loads(raw); sizes.append(len(raw))
        x,y=e.get('x'),e.get('y'); t=json.dumps((e.get('preview') or {}).get('defender_modifier_text') or {})
        for v in st.get('rivals') or []:
            us=[u for u in v.get('units') or [] if (u['x'],u['y'])==(x,y) and u.get('combat',0)>0]
            if not us: continue
            city=any((q.get('x'),q.get('y'))==(x,y) for q in v.get('cities') or [])
            named='from Oligarchy' in t
            cls=sorted({(u.get('class') or 'none').replace('PROMOTION_CLASS_','') for u in us})
            amb[len(us)]+=1
            ok=all(k in('MELEE','ANTI_CAVALRY','NAVAL_MELEE','MONK') for k in cls)
            c['gov' if v.get('government')=='GOVERNMENT_OLIGARCHY' else 'other gov',cls[0] if len(cls)==1 else 'mixed','city' if city else 'embarked' if us[0].get('embarked') else '',named]+=1
            if ok and not city: seq[run,v['player']].append((e['turn'],v.get('government'),named))
for k,v in sorted(c.items(),key=str): print(k,v)
print(amb, 'state row bytes', sorted(sizes)[len(sizes)//2], max(sizes), 'boards',len(sizes))
hit=collections.Counter()
for k,rows in seq.items():
    last=None
    for turn,g,n in rows:
        if g!='GOVERNMENT_OLIGARCHY':
            say= last is not None and last[1]==g and last[2]
            hit[say,n]+=1
        last=(turn,g,n)
print('rule says, host says',hit)
