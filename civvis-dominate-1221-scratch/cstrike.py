# city strikes on units: what strength does the damage say the city hit with?
import json,glob,collections,math,statistics as st
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; U=json.load(open('/Users/civvis/CIVVIS/data/units.json'))
out=[]; keys=None
for f in sorted(glob.glob(S+'logs/*/events.jsonl')):
    cit={}; units={}
    for l in open(f,errors='replace'):
        if '"favor_sources"' in l:
            e=json.loads(l); cit={}
            def walk(o):
                if isinstance(o,dict):
                    if 'ranged_strength' in o and 'x' in o and 'defense' in o: cit[o['x'],o['y']]=o
                    for v in o.values(): walk(v)
                elif isinstance(o,list):
                    for v in o: walk(v)
            walk(e); units={u['id']:u for u in e['units']}; continue
        if '"kind": "combat"' not in l: continue
        e=json.loads(l); a,d=e.get('attacker') or {},e.get('defender') or {}
        if a.get('type')!='district' or d.get('type')!='unit': continue
        if keys is None: keys=1; print(json.dumps(e)[:700])
        c=cit.get((a['x'],a['y'])); k=d['kind'][5:].lower()
        if not c or k not in U or e['defender_killed'] or not e['damage_to_defender'] or c.get('ranged_strength') is None: continue
        out.append(dict(run=f.split('/')[-2],turn=e['turn'],ours=a['player']==0,rs=c['ranged_strength'],cd=c.get('damage') or 0,dmg=e['damage_to_defender'],dk=k,ds=U[k].get('strength',0),dhp=d['hp'],dp=d['player'],fort=(units.get(d['id']) or {}).get('fortify_turns')))
json.dump(out,open(S+'cstrike.json','w')); print(len(out))
def implied(r): return 25.4949*math.log(r['dmg']/29.5)   # attack minus defence
for ours in (True,False):
    for band in ((0,1),(1,60),(60,120),(120,200)):
        v=[implied(r)-(r['rs']-r['ds']+(100-r['dhp'])/10) for r in out if r['ours']==ours and band[0]<=r['cd']<band[1] and r['dmg']>=5]
        if len(v)>8: print('ours' if ours else 'rival','city damage',band,'n',len(v),'implied minus reported: median',round(st.median(v),1),'mean',round(st.mean(v),1),'quartiles',[round(x,1) for x in st.quantiles(v,n=4)])
