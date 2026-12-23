import json,glob,concurrent.futures as cf,os
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
R=json.load(open(os.path.expanduser('~/civvis-great-people-join-the-roster-e584/data/great_people.json')))
W={k:v['effects'] for k,v in R.items() if {'gold','wonder_production','envoys'}&set(v.get('effects') or {})}
def q(s,x,y):
    for c in s['cities']:
        if (c['x'],c['y'])==(x,y) or any((d['x'],d['y'])==(x,y) for d in c.get('districts') or []): return c
def one(f):
    prev=None; pend=[]; out=[]
    for l in open(f,errors='ignore'):
        if '"kind": "gp"' in l and '"activated"' in l:
            e=json.loads(l); n=e.get('individual','').replace('GREAT_PERSON_INDIVIDUAL_','').lower()
            if n in W: pend.append((n,e['turn'],e.get('x'),e.get('y'),prev))
        elif '"kind": "state"' in l:
            try: e=json.loads(l)
            except Exception: continue
            if pend and e['turn']>pend[0][1]:
                for n,t,x,yy,b in pend:
                    if not b: continue
                    r=[n,t,W[n],'gold',round(b.get('gold') or 0),'+',round(b.get('gold_per_turn') or 0),'->',round(e.get('gold') or 0)]
                    if 'wonder_production' in W[n]:
                        r+=[[(c['name'],{k:v for k,v in c.items() if 'produc' in k or 'build' in k and k not in('buildings',)}) for c in s['cities'] if any('PRODUC' in str(k).upper() for k in c)][:0] for s in (b,)]
                        ca=q(b,x,yy); cb=q(e,x,yy)
                        for z in (ca,cb): r.append({k:(v if not isinstance(v,(list,dict)) or len(str(v))<160 else str(v)[:160]) for k,v in (z or {}).items() if k in('name','producing','production_progress','production_cost','current_production','queue','production','building','progress')})
                    out.append(r)
                pend=[]
            prev=e
    return out
def main():
    n=0
    with cf.ProcessPoolExecutor(5) as ex:
        for r in ex.map(one,glob.glob(S+'logs/*/events.jsonl')):
            for x in r: print(*x)
if __name__=='__main__': main()
